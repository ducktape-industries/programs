//! The list of what runs here: how much is new and the one vote for all of it, search and filter, then
//! each group.
use view::design::{Items, Kind, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use super::unread::{Part, READING};
use super::words::{NONE_MATCH, NOT_ALLOWED, OFFERS_NOTHING, many, news, state};
use super::{On, core, strong, to_network_settings, unread};
use crate::core::Core;
use crate::shelf::Offering;
use crate::{Filter, Group, Place, Software};

pub const ID: &str = "apps-list";

const FOLLOWS_NOTHING: &str = "This network takes new versions of its apps from networks it follows, and it follows none yet.";

const THE_NODES_OWN: &str = "These updates come with the ducktape this node runs. Nobody can say they are newer than what this network runs: if that ducktape is an old one, so are they.";

/// What a followed network still sends, or why the validators could not be asked for it.
fn coming(on: On) -> Vec<String> {
    let coming = on.view.coming.ready().into_iter().flatten();
    let says = coming.filter_map(|coming| {
        let sender = on.shelf.sender(coming.link, &coming.channel)?;
        let updates = |count: usize| many(count, "update", "updates");
        if let Some(why) = &coming.refused {
            return Some(format!(
                "The validators could not be asked for what {sender} sent: {why}"
            ));
        }
        let still_sends = coming.says.is_none() && !coming.waiting.is_empty();
        match (coming.on_the_way.len(), still_sends) {
            (0, false) => None,
            (0, true) => Some(format!(
                "{sender} is still sending. {} came so far.",
                updates(coming.waiting.len())
            )),
            (left, _) => Some(format!("{} from {sender} on the way.", updates(left))),
        }
    });
    says.collect()
}

fn head(on: On, cx: &mut Context<Software>) -> Div {
    let (view, shelf) = (on.view, on.shelf);
    let news = news(on);
    let core = view.core.ready().and_then(Core::update);
    let goes = core.into_iter().count() + shelf.outdated().len();
    let says = (news > 0).then(|| strong(many(news, "new version", "new versions"), on));
    let verb = (goes > 1).then(|| {
        let pressed = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.open_all(cx));
        design::button(
            "apps-update-all",
            "Vote on all",
            on.ladder,
            on.theme,
            pressed,
        )
        .kind(Kind::Outline)
        .enabled(view.busy.is_none())
    });
    let says = says.map(|says| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::SM)
            .child(says)
            .children(verb)
    });
    let offers_nothing = shelf.offering == Offering::Nothing;
    let are_the_nodes = shelf.channels.is_none() && shelf.updates() > 0;
    let notes = [
        offers_nothing.then_some(OFFERS_NOTHING),
        shelf.follows_nothing().then_some(FOLLOWS_NOTHING),
        are_the_nodes.then_some(THE_NODES_OWN),
    ];
    let notes = notes.into_iter().flatten().map(str::to_owned);
    let notes = coming(on).into_iter().chain(notes);
    let follows_nothing = shelf.follows_nothing();
    let settings = follows_nothing.then(|| to_network_settings("apps-follow", on));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(says)
        .children(notes.map(|note| design::quiet(note, on.theme)))
        .children(settings.flatten())
}

fn filters(on: On, cx: &mut Context<Software>) -> Stateful<Div> {
    let apps = on.shelf.rows();
    let nodes = [Place::Core, Place::Halo].len();
    let running = nodes + apps.iter().filter(|app| on.shelf.runs(app)).count();
    let all = nodes + apps.len();
    let choice = |id: &'static str, name: &str, count: usize| {
        let label = format!("{name} {}", design::grouped(count as u64));
        (ElementId::Name(id.into()), SharedString::from(label))
    };
    let choices = [
        choice("apps-all", "All", all),
        choice("apps-running", "Running", running),
        choice("apps-to-add", "To add", all - running),
    ];
    let picked = match on.view.filter {
        Filter::All => 0,
        Filter::Running => 1,
        Filter::ToAdd => 2,
    };
    let pick = cx.processor(|view: &mut Software, index: usize, _, cx| {
        let filter = match index {
            1 => Filter::Running,
            2 => Filter::ToAdd,
            _ => Filter::All,
        };
        view.set_filter(filter, cx)
    });
    design::segmented(
        "apps-filter",
        "Show",
        on.ladder,
        on.theme,
        Some(picked),
        choices,
        pick,
    )
}

/// What a row is called on the page: an app of the network may be named core or halo too.
fn key(place: &Place) -> String {
    match place {
        Place::App(app) => format!("app-{app}"),
        Place::Core => "the-core".to_owned(),
        Place::Halo => "the-halo".to_owned(),
        Place::All => "everything".to_owned(),
    }
}

/// A state at a row's end: a dot beside it says that something is to do, or that something is wrong.
pub fn word(on: On, id: impl Into<ElementId>, word: String, tone: Tone) -> Stateful<Div> {
    let is_plain = matches!(tone, Tone::Quiet);
    if !is_plain {
        return design::status(id, word, tone, on.theme);
    }
    div()
        .id(id)
        .flex_none()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.muted)
        .child(word)
}

fn app_caption(on: On, app: &str) -> String {
    let runs = on.shelf.pack.runs.get(app);
    let before = runs.and_then(|runs| runs.before.as_ref());
    match before {
        Some(before) => format!("From {}", design::day(before.time)),
        None => on.shelf.summary(app),
    }
}

fn row(
    on: On,
    place: &Place,
    chosen: Option<&Place>,
    (items, index): (&Items, usize),
) -> Stateful<Div> {
    let is_picked = chosen == Some(place);
    let On { ladder, theme, .. } = on;
    let name = super::title(Some(on.shelf), place);
    let (caption, stands) = match place.app() {
        Some(app) => {
            let (word, tone) = state(on, app);
            (app_caption(on, app), Some((word.to_owned(), tone)))
        }
        None => (core::caption(on, place), core::state(on, place)),
    };
    let key = key(place);
    let id = ElementId::Name(format!("state-of-{key}").into());
    let (state, status) = match stands {
        Some((state, tone)) => (state.clone(), word(on, id, state, tone)),
        None => {
            let reading = design::reading(id, READING, theme);
            (READING.to_owned(), reading.flex_none())
        }
    };
    let says = match caption.is_empty() {
        true => state,
        false => format!("{state}. {caption}"),
    };
    let says_more = !caption.is_empty();
    let caption = says_more.then(|| design::row_caption(caption, ladder, theme));
    let words = design::row_words(design::row_title(name.clone(), ladder, theme));
    let words = words.children(caption);
    let row = design::row(ElementId::Name(key.into()), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_shrink_0()
        .child(words)
        .child(status);
    let row = design::pressed(row, ladder)
        .when(is_picked, |row| row.bg(theme.accent_soft))
        .aria_label(name)
        .aria_description(says)
        .aria_selected(is_picked);
    items.item(index, row, Role::ListBoxOption)
}

/// `after_others` that run too: the last group of them holds the rest, not all.
fn group_name(group: Group, after_others: bool) -> &'static str {
    match group {
        Group::Nodes => "Nodes",
        Group::Updates => "New versions",
        Group::NotAllowed => NOT_ALLOWED,
        Group::Running if after_others => "Also running",
        Group::Running => "Running",
        Group::ToAdd => "To add",
        Group::Views => "Views",
    }
}

/// The head over rows, with how many there are.
pub fn counted(on: On, name: &'static str, count: usize) -> Stateful<Div> {
    let id = format!("apps-group-{name}");
    design::section_head(id, name, on.ladder, on.theme)
        .flex_shrink_0()
        .child(design::grouped(count as u64))
}

pub fn side(on: On, chosen: Option<&Place>, cx: &mut Context<Software>) -> Stateful<Div> {
    let On {
        view,
        shelf,
        ladder,
        theme,
        ..
    } = on;
    let changed = cx.listener(|_: &mut Software, _: &view::wire::TextChange, _, cx| cx.notify());
    let input = Input::new("apps-search", &view.search, "Search software")
        .placeholder("Search")
        .on_change(changed);
    let field = design::field(input, ladder, theme).lead("search");
    let is_filtered = view.query().is_empty() && shelf.offers_apps();
    let filters = is_filtered.then(|| filters(on, cx));
    let find = head(on, cx)
        .flex_shrink_0()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(field.into_element())
        .children(filters);
    let mut side = div()
        .id("apps-shelf")
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(find)
        .children(unread::parts(on, cx));
    if let Some(refusal) = view.nodes.unread() {
        let why = design::sentence(refusal);
        let part = Part {
            name: "apps-nodes",
            words: format!("What apps may do on a node could not be read: {why}"),
            is_read_again: view.nodes.is_tried(),
            reads_again: Software::reread_nodes,
        };
        side = side.child(unread::again(on, part, cx));
    }
    let listed = view.listed(shelf);
    if listed.is_empty() {
        let none = design::quiet(NONE_MATCH, theme)
            .px(design::space::BLOCK)
            .py(design::space::SM);
        return side.child(none);
    }
    side.child(shelf_list(on, chosen, listed, cx))
}

fn shelf_list(
    on: On,
    chosen: Option<&Place>,
    groups: Vec<(Group, Vec<Place>)>,
    cx: &mut Context<Software>,
) -> Stateful<Div> {
    let view = on.view;
    let places = groups.iter().flat_map(|(_, listed)| listed);
    let places: Vec<Place> = places.cloned().collect();
    let picked = view.place();
    let active = places.iter().position(|place| *place == picked);
    let is_beside = chosen.is_some();
    let (moved, pressed) = (places.clone(), places);
    let list = design::composite(ID, Role::ListBox, "Software")
        .active(active.unwrap_or(0), moved.len())
        .on_move(
            cx.processor(move |view: &mut Software, index: usize, _, cx| {
                let place = moved[index].clone();
                match is_beside {
                    true => view.select(place, cx),
                    false => view.point(place, cx),
                }
            }),
        )
        .on_press(cx.listener(
            move |view: &mut Software, press: &design::Press, window, cx| {
                view.select(pressed[press.index].clone(), cx);
                let is_away = is_beside | window.touch();
                if !is_away {
                    window.focus("apps-app-page-back");
                }
            },
        ));
    let items = list.items();
    let mut list = list.build().flex_shrink_0().flex().flex_col();
    let mut index = 0;
    let after_others = groups
        .iter()
        .any(|(group, _)| matches!(group, Group::Updates | Group::NotAllowed));
    for (group, listed) in groups {
        list = list.child(counted(on, group_name(group, after_others), listed.len()));
        for place in listed {
            list = list.child(row(on, &place, chosen, (&items, index)));
            index += 1;
        }
    }
    list
}
