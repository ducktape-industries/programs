//! The list of what runs here: how much is new and the one vote for all of it, search and filter, then
//! each group.
use view::design::{Items, Kind, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use super::unread::Part;
use super::words::{news, state};
use super::{On, core, strong, to_network_settings, unread};
use crate::channel::Coming;
use crate::core::Core;
use crate::shelf::Offering;
use crate::{Filter, Group, Place, Software};

pub const ID: &str = "apps-list";

fn coming(on: On) -> Vec<String> {
    let coming = on.view.coming.ready().into_iter().flatten();
    coming.filter_map(|coming| comes(on, coming)).collect()
}

/// What a followed network still sends and what holds that up, or why the validators could not be asked for it.
fn comes(on: On, coming: &Coming) -> Option<String> {
    let Coming { brings, held_up } = coming;
    let sender = on.shelf.sender(brings.link, &brings.channel)?;
    if let Some(why) = &brings.refused {
        return Some(say!(validators_could_not_be_asked, sender, why));
    }
    let still_sends = brings.says.is_none() && !brings.waiting.is_empty();
    match (brings.on_the_way.len(), still_sends) {
        (0, false) => None,
        (0, true) => Some(say!(
            sender_is_still_sending_waiting,
            sender,
            waiting = brings.waiting.len()
        )),
        (left, _) => Some(match held_up {
            Some(why) => say!(left_from_sender_held_up, left, sender, why),
            None => say!(left_from_sender_on_way, left, sender),
        }),
    }
}

fn head(on: On, cx: &mut Context<Software>) -> Div {
    let (view, shelf) = (on.view, on.shelf);
    let news = news(on);
    let core = view.core.ready().and_then(Core::update);
    let goes = core.into_iter().count() + shelf.outdated().len();
    let says = (news > 0).then(|| strong(say!(news_new_versions, news), on));
    let verb = (goes > 1).then(|| {
        let pressed = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.open_all(cx));
        design::button(
            "apps-update-all",
            say!(vote_on_all),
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
    let offers = match shelf.offering {
        Offering::Nothing => Some(say!(node_this_app_is_connected)),
        Offering::Untold => Some(say!(this_node_does_not_say_what_it_offers)),
        Offering::Apps | Offering::Unread(_) => None,
    };
    let are_the_nodes = shelf.channels.is_none() && shelf.updates() > 0;
    let notes = [
        offers,
        shelf
            .follows_nothing()
            .then_some(say!(this_network_takes_new_versions)),
        shelf
            .awaits_a_link()
            .then_some(say!(this_network_takes_new_versions_from)),
        are_the_nodes.then_some(say!(these_updates_come_with_ducktape)),
    ];
    let notes = notes.into_iter().flatten().map(str::to_owned);
    let notes = coming(on).into_iter().chain(notes);
    let is_sent_nothing = shelf.follows_nothing() || shelf.awaits_a_link();
    let settings = is_sent_nothing.then(|| to_network_settings("apps-follow", on));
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
        choice("apps-all", say!(all), all),
        choice("apps-running", say!(running), running),
        choice("apps-to-add", say!(to_add), all - running),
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
        say!(show),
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
        Place::Own => "an-own-app".to_owned(),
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
    let summary = on.shelf.summary(app);
    if !summary.is_empty() {
        return summary;
    }
    let runs = on.shelf.pack.runs.get(app);
    let before = runs.and_then(|runs| runs.before.as_ref());
    before.map_or(summary, |before| {
        say!(from_time, time = design::day(before.time))
    })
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
            let reading = design::reading(id, say!(reading), theme);
            (say!(reading).to_owned(), reading.flex_none())
        }
    };
    let says = match caption.is_empty() {
        true => state,
        false => format!("{state}. {caption}"),
    };
    let says_more = !caption.is_empty();
    let caption = says_more.then(|| design::row_caption(caption, ladder, theme));
    let words = design::row_words(super::full_title(on, name.clone()));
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
fn group_named(group: Group, after_others: bool) -> (&'static str, &'static str) {
    match group {
        Group::Own => ("apps-group-own", say!(made_here)),
        Group::Nodes => ("apps-group-nodes", say!(nodes)),
        Group::Updates => ("apps-group-updates", say!(new_versions)),
        Group::NotAllowed => ("apps-group-not-allowed", say!(not_allowed_yet)),
        Group::Running if after_others => ("apps-group-running", say!(also_running)),
        Group::Running => ("apps-group-running", say!(running)),
        Group::ToAdd => ("apps-group-to-add", say!(to_add)),
        Group::Views => ("apps-group-views", say!(views)),
    }
}

/// The head over rows, with how many there are.
pub fn counted(on: On, (id, name): (&'static str, &'static str), count: usize) -> Stateful<Div> {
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
    let input = Input::new("apps-search", &view.search, say!(search_software))
        .placeholder(say!(search))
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
            words: say!(what_apps_may_do_on, why),
            is_read_again: view.nodes.is_tried(),
            reads_again: Software::reread_nodes,
        };
        side = side.child(unread::again(on, part, cx));
    }
    let listed = view.listed(shelf);
    if listed.is_empty() {
        let none = design::quiet(say!(nothing_here_matches), theme)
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
    let list = design::composite(ID, Role::ListBox, say!(software))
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
        list = list.child(counted(on, group_named(group, after_others), listed.len()));
        for place in listed {
            list = list.child(row(on, &place, chosen, (&items, index)));
            index += 1;
        }
    }
    list
}
