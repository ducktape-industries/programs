//! The list of apps: one button for every update that waits, search and filter, then each group.
use view::design::Kind;
use view::prelude::*;
use view::{Div, Stateful};

use super::words::{NOT_ALLOWED, NOT_YOURS_TO_RELEASE, state};
use super::{On, danger, problems};
use crate::channel::{self, Channels, Update};
use crate::{Apps, Busy, Filter, Group};

const FOLLOWS_NOTHING: &str =
    "This network follows no release channel, so nothing arrives until it does.";

fn released(channels: &Channels) -> Vec<String> {
    let count = |of: fn(&Update) -> bool| {
        let counted = channels.updates.iter().filter(|update| of(update));
        counted.count()
    };
    let others = count(|update| update.waits && !update.yours);
    let reviewed = match count(|update| matches!(update.stands, channel::Stands::Review(_))) {
        0 => None,
        1 => Some("1 update breaks what runs now, so an agent reviews it first.".to_owned()),
        many => Some(format!(
            "{} updates break what runs now, so an agent reviews them first.",
            design::grouped(many as u64)
        )),
    };
    let nothing = (!channels.follows).then(|| FOLLOWS_NOTHING.to_owned());
    let others = (others > 0).then(|| NOT_YOURS_TO_RELEASE.to_owned());
    [nothing, others, reviewed].into_iter().flatten().collect()
}

fn head(on: On, cx: &mut Context<Apps>) -> Div {
    let (view, shelf) = (on.view, on.shelf);
    let left = shelf.released_to_go() + shelf.outdated().len();
    let verb = (left > 0).then(|| {
        let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.update_all(cx));
        let label = format!("Update all · {}", design::grouped(left as u64));
        let verb = design::button("apps-update-all", label, on.ladder, on.theme, pressed)
            .kind(Kind::Primary)
            .enabled(view.busy.is_none())
            .busy(view.busy == Some(Busy::Releasing));
        div().flex().child(verb)
    });
    let notes = shelf.channels.iter().flat_map(released);
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(verb)
        .children(notes.map(|words| design::quiet(words, on.theme)))
        .children(problems(view.said(&[Busy::Releasing]), on))
}

fn filters(on: On, cx: &mut Context<Apps>) -> Stateful<Div> {
    let apps = on.shelf.apps();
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

fn row(on: On, app: &str, is_picked: bool, cx: &mut Context<Apps>) -> Stateful<Div> {
    let On { ladder, theme, .. } = on;
    let id = |prefix: &str| ElementId::Name(format!("{prefix}-{app}").into());
    let name = on.shelf.title(app).to_owned();
    let summary = on.shelf.summary(app).to_owned();
    let (word, tone) = state(on, app);
    let words = design::row_words(design::row_title(name.clone(), ladder, theme))
        .child(design::row_caption(summary, ladder, theme));
    let row = design::row(id("app"), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_shrink_0()
        .child(words)
        .child(design::status(id("app-state"), word, tone, theme));
    let (row, toggled) = match is_picked {
        true => (row.bg(theme.accent_soft), view::Toggled::True),
        false => (row, view::Toggled::False),
    };
    let chosen = app.to_owned();
    let pressed = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.select(chosen.clone(), cx);
    });
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(format!("Show {name}"))
        .aria_toggled(toggled)
        .focusable()
        .on_click(pressed)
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

fn is_shown(on: On, query: &str, app: &str) -> bool {
    if !query.is_empty() {
        let words = format!("{} {}", on.shelf.title(app), on.shelf.summary(app));
        return words.to_lowercase().contains(query);
    }
    match on.view.filter {
        Filter::All => true,
        Filter::Running => on.shelf.runs(app),
        Filter::ToAdd => !on.shelf.runs(app),
    }
}

pub fn side(on: On, chosen: Option<&str>, cx: &mut Context<Apps>) -> Stateful<Div> {
    let On {
        view,
        shelf,
        ladder,
        theme,
    } = on;
    let query = view.search.text().trim().to_lowercase();
    let changed = cx.listener(|_: &mut Apps, _: &view::wire::TextChange, _, cx| cx.notify());
    let input = Input::new("apps-search", &view.search, "Search apps").on_change(changed);
    let field = design::field(input, ladder, theme).lead("search");
    let filters = query.is_empty().then(|| filters(on, cx));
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
        .child(find);
    if let Loadable::Failed(refusal) = &*view.nodes {
        let unread = format!(
            "What apps may do on a node could not be read: {}",
            design::sentence(refusal)
        );
        side = side.child(
            danger(unread, on)
                .px(design::space::BLOCK)
                .py(design::space::SM),
        );
    }
    for (group, apps) in view.grouped(shelf) {
        let listed: Vec<&str> = apps
            .into_iter()
            .filter(|app| is_shown(on, &query, app))
            .collect();
        if listed.is_empty() {
            continue;
        }
        side = side.child(
            div()
                .flex_shrink_0()
                .flex()
                .justify_between()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(group_name(group))
                .child(design::grouped(listed.len() as u64)),
        );
        for app in listed {
            side = side.child(row(on, app, chosen == Some(app), cx));
        }
    }
    side
}
