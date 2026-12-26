//! The list of apps: one button for every update that waits, search and filter, then each group.
use view::design::{Items, Kind};
use view::prelude::*;
use view::{Div, Stateful};

use super::unread::Part;
use super::words::{NONE_MATCH, NOT_ALLOWED, OFFERS_NOTHING, state};
use super::{On, to_network_settings, unread, went};
use crate::shelf::Offering;
use crate::{Apps, Busy, Filter, Group};

pub const ID: &str = "apps-list";

const FOLLOWS_NOTHING: &str =
    "This network takes its updates from networks it follows. It follows none yet, so none come.";

const THE_NODES_OWN: &str = "These updates come with the ducktape this node runs. Nobody can say they are newer than what this network runs: if that ducktape is an old one, so are they.";

fn head(on: On, cx: &mut Context<Apps>) -> Div {
    let (view, shelf) = (on.view, on.shelf);
    let left = shelf.to_fetch().len() + shelf.outdated().len();
    let fetches = Busy::Fetching { all: true };
    let verb = (left > 0).then(|| {
        let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.update_all(cx));
        let label = format!("Update all · {}", design::grouped(left as u64));
        let verb = design::button("apps-update-all", label, on.ladder, on.theme, pressed)
            .kind(Kind::Primary)
            .enabled(view.busy.is_none())
            .busy(view.busy == Some(fetches));
        div().flex().child(verb)
    });
    let offers_nothing = shelf.offering == Offering::Nothing;
    let are_the_nodes = shelf.channels.is_none() && shelf.updates() > 0;
    let notes = [
        offers_nothing.then_some(OFFERS_NOTHING),
        shelf.follows_nothing().then_some(FOLLOWS_NOTHING),
        are_the_nodes.then_some(THE_NODES_OWN),
    ];
    let notes = notes.into_iter().flatten();
    let follows_nothing = shelf.follows_nothing();
    let settings = follows_nothing.then(|| to_network_settings("apps-follow", on));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(verb)
        .children(notes.map(|note| design::quiet(note, on.theme)))
        .children(settings.flatten())
        .children(went(on, &[fetches]))
}

fn filters(on: On, cx: &mut Context<Apps>) -> Stateful<Div> {
    let apps = on.shelf.rows();
    let running = apps.iter().filter(|app| on.shelf.runs(app)).count();
    let choice = |id: &'static str, name: &str, count: usize| {
        let label = format!("{name} {}", design::grouped(count as u64));
        (ElementId::Name(id.into()), SharedString::from(label))
    };
    let choices = [
        choice("apps-all", "All", apps.len()),
        choice("apps-running", "Running", running),
        choice("apps-to-add", "To add", apps.len() - running),
    ];
    let picked = match on.view.filter {
        Filter::All => 0,
        Filter::Running => 1,
        Filter::ToAdd => 2,
    };
    let pick = cx.processor(|view: &mut Apps, index: usize, _, cx| {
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

fn row_key(app: &str) -> ElementId {
    ElementId::Name(format!("app-{app}").into())
}

fn row(on: On, app: &str, chosen: Option<&str>, (items, index): (&Items, usize)) -> Stateful<Div> {
    let is_picked = chosen == Some(app);
    let On { ladder, theme, .. } = on;
    let id = |prefix: &str| ElementId::Name(format!("{prefix}-{app}").into());
    let name = on.shelf.title(app).to_owned();
    let summary = on.shelf.summary(app);
    let (word, tone) = state(on, app);
    let says = format!("{word}. {summary}");
    let status = design::status(id("app-state"), word, tone, theme);
    let words = design::row_words(design::row_title(name.clone(), ladder, theme))
        .child(design::row_caption(summary, ladder, theme));
    let row = design::row(row_key(app), ladder, theme)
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

fn group_name(group: Group) -> &'static str {
    match group {
        Group::Updates => "Updates",
        Group::NotAllowed => NOT_ALLOWED,
        Group::Running => "Running",
        Group::ToAdd => "To add",
        Group::Views => "Views",
    }
}

pub fn side(on: On, chosen: Option<&str>, cx: &mut Context<Apps>) -> Stateful<Div> {
    let On {
        view,
        shelf,
        ladder,
        theme,
        ..
    } = on;
    let changed = cx.listener(|_: &mut Apps, _: &view::wire::TextChange, _, cx| cx.notify());
    let input = Input::new("apps-search", &view.search, "Search apps")
        .placeholder("Search apps")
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
    if let Loadable::Failed(refusal) = &*view.nodes {
        let why = design::sentence(refusal);
        let part = Part {
            name: "apps-nodes",
            words: format!("What apps may do on a node could not be read: {why}"),
            is_read_again: false,
            reads_again: Apps::reread_nodes,
        };
        side = side.child(unread::again(on, part, cx));
    }
    let listed = view.listed(shelf);
    let leaves_none = listed.is_empty() && !shelf.rows().is_empty();
    if leaves_none {
        let none = design::quiet(NONE_MATCH, theme)
            .px(design::space::BLOCK)
            .py(design::space::SM);
        return side.child(none);
    }
    let has_rows = !listed.is_empty();
    side.children(has_rows.then(|| shelf_list(on, chosen, listed, cx)))
}

fn shelf_list(
    on: On,
    chosen: Option<&str>,
    groups: Vec<(Group, Vec<&str>)>,
    cx: &mut Context<Apps>,
) -> Stateful<Div> {
    let (view, ladder, theme) = (on.view, on.ladder, on.theme);
    let apps: Vec<String> = groups
        .iter()
        .flat_map(|(_, listed)| listed.iter().map(|app| (*app).to_owned()))
        .collect();
    let picked = view.app();
    let active = apps.iter().position(|app| picked.as_ref() == Some(app));
    let is_beside = chosen.is_some();
    let (moved, pressed) = (apps.clone(), apps);
    let list = design::composite(ID, Role::ListBox, "Apps")
        .active(active.unwrap_or(0), moved.len())
        .on_move(cx.processor(move |view: &mut Apps, index: usize, _, cx| {
            let app = moved[index].clone();
            match is_beside {
                true => view.select(app, cx),
                false => view.point(app, cx),
            }
        }))
        .on_press(
            cx.listener(move |view: &mut Apps, press: &design::Press, window, cx| {
                view.select(pressed[press.index].clone(), cx);
                let is_away = is_beside | window.touch();
                if !is_away {
                    window.focus("apps-app-page-back");
                }
            }),
        );
    let items = list.items();
    let mut list = list.build().flex_shrink_0().flex().flex_col();
    let mut index = 0;
    for (group, listed) in groups {
        let counted = design::grouped(listed.len() as u64);
        list = list.child(
            design::section_head(
                format!("apps-group-{}", group_name(group)),
                group_name(group),
                ladder,
                theme,
            )
            .flex_shrink_0()
            .child(counted),
        );
        for app in listed {
            list = list.child(row(on, app, chosen, (&items, index)));
            index += 1;
        }
    }
    list
}
