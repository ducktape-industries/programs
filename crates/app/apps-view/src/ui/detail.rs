//! The picked app's pane: the one act it takes under its name, which on a page of its own the head
//! says, what the network has yet to allow it, what it is, its part on a node, and its code behind a
//! closed row.
use view::design::Kind;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::unread::Part;
use super::words::{counted, state};
use super::{On, adding, codes, group, heading, released, undo, unread, update, warning, went};
use crate::pack::{Checked, Stands};
use crate::{Apps, Busy, has_nothing_yet, old_page};

pub const NOT_ON_A_NODE: &str = "Not allowed on a node yet";
const UP_TO_DATE: &str = "Up to date with what this node offers.";
const UNTIL_ALLOWED: &str = "This does not work until the validators' vote allows it. The vote is refused while the owner of a node it runs on does not allow it there.";
const UNTIL_OTHERS_ALLOW: &str =
    "This does not work until the validators' vote allows it, and you hold no vote.";

pub fn checked<'a>(on: On<'a>, app: &str) -> Option<&'a Checked> {
    let checked = on.view.checked.as_ref();
    checked.filter(|checked| checked.covers(app))
}

fn waits(on: On, app: &str, cx: &mut Context<Apps>) -> Option<Div> {
    let On {
        view,
        ladder,
        theme,
        ..
    } = on;
    let nodes = view.nodes.ready()?;
    let row = nodes.lacks.get(app)?;
    let lead = format!(
        "{} The code this one runs now also asks to:",
        hosting_view::ON_A_NODE
    );
    let asks = row.asks().into_iter();
    let waits = group()
        .child(heading(NOT_ON_A_NODE, on))
        .child(design::quiet(lead, theme))
        .children(asks.map(|words| hosting_view::asked(words, ladder)));
    if let Some(why) = row.unnamed() {
        return Some(waits.child(design::quiet(why, theme)));
    }
    if nodes.voices.is_empty() {
        return Some(waits.child(design::quiet(UNTIL_OTHERS_ALLOW, theme)));
    }
    let votes = row.standing(&nodes.voices, &nodes.motions);
    let cast = (votes.cast > 0).then(|| counted(votes.cast, nodes.needed));
    let waits = waits.children(cast.map(|words| design::fact("Votes", words, ladder, theme)));
    if votes.mine_are_in {
        let others = "Your vote is in. Other validators allow it on this page too.";
        return Some(waits.child(warning(others, on)));
    }
    let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.allow(cx));
    let verb = design::button("apps-allow", "Allow", ladder, theme, pressed)
        .kind(Kind::Primary)
        .enabled(view.busy.is_none())
        .busy(view.busy == Some(Busy::Allowing));
    let waits = waits
        .child(design::quiet(UNTIL_ALLOWED, theme))
        .children(went(on, &[Busy::Allowing]))
        .child(div().flex().child(verb));
    Some(waits)
}

fn on_a_node(on: On, app: &str, cx: &mut Context<Apps>) -> Option<Div> {
    let view = on.view;
    let is_running = on.shelf.runs(app);
    let is_unread = is_running && has_nothing_yet(&view.picked);
    if is_unread {
        return Some(design::section(on.theme).child(unread::reading("apps-node", on)));
    }
    if let Some(Err(why)) = view.shown(app) {
        let part = Part {
            name: "apps-node",
            words: why.clone(),
            is_read_again: false,
            reads_again: Apps::reread_picked,
        };
        let line = is_running.then(|| unread::again(on, part, cx));
        return line.map(|line| design::section(on.theme).child(line));
    }
    let shown = hosting_view::Shown {
        title: on.shelf.title(app),
        running: is_running,
        busy: view.busy.is_some(),
        pressed: view.hosting(app),
        problem: view.said(&[Busy::Hosting]).first().map(String::as_str),
        here: view.here.ready().and_then(hosting_view::Door::halo),
    };
    let hosted = view.hosted(app)?;
    Some(hosting_view::section(
        hosted,
        &shown,
        on.ladder,
        on.theme,
        cx,
        Apps::press,
    ))
}

fn settled(on: On, app: &str) -> Option<Div> {
    let shelf = on.shelf;
    if shelf.pack.was_undone(app).is_some() {
        return undo::was_undone(on, app);
    }
    if shelf.pack.stands(app) != Stands::Same {
        return None;
    }
    let words = match &shelf.channels {
        None => UP_TO_DATE.to_owned(),
        Some(_) => {
            let release = shelf.release(&shelf.pack.runs.get(app)?.code)?;
            let sender = shelf.sender(release.link, &release.channel)?;
            format!("Up to date with what {sender} released.")
        }
    };
    Some(design::quiet(words, on.theme))
}

fn otherwise_named(on: On, app: &str) -> Option<Div> {
    let in_the_pack = on.shelf.pack.names_in_the_pack.get(app)?;
    let is_the_packs = on.shelf.channels.is_none();
    let words = format!(
        "This network runs it as {app}, and this node's pack names it {in_the_pack}. It cannot be updated here until both names are the same."
    );
    is_the_packs.then(|| design::quiet(words, on.theme))
}

fn groups(on: On, app: &str, cx: &mut Context<Apps>) -> Vec<Div> {
    let update_asks = checked(on, app).and_then(|checked| on.shelf.pack.asks_with(checked));
    let is_asked_there = update_asks.is_some_and(|asks| asks.contains_key(app));
    let mut groups = released::groups(on, app, cx);
    groups.extend(update::groups(on, app, cx));
    groups.extend(adding::groups(on, app, cx));
    groups.extend(otherwise_named(on, app));
    if !is_asked_there {
        groups.extend(waits(on, app, cx));
    }
    if groups.is_empty() {
        groups.extend(settled(on, app));
    }
    groups.extend(undo::last_update(on, app, cx));
    groups
}

fn stands(on: On, app: &str) -> Stateful<Div> {
    let (word, tone) = state(on, app);
    design::status("app-detail-state", word, tone, on.theme)
}

fn named(on: On, app: &str) -> Div {
    let On {
        shelf,
        ladder,
        theme,
        ..
    } = on;
    design::status_line(
        design::row_title(shelf.title(app).to_owned(), ladder, theme)
            .id("apps-detail-title")
            .role(Role::Heading)
            .aria_level(2)
            .font_weight(FontWeight::MEDIUM),
        Some(stands(on, app).into_any_element()),
        None,
        Some(app.to_owned().into()),
        ladder,
        theme,
    )
}

/// Who names the app: the head of a page of its own, or the pane beside the shelf.
#[derive(Clone, Copy)]
pub enum Named {
    ByTheHead,
    ByThePane,
}

pub fn pane(on: On, app: &str, by: Named, cx: &mut Context<Apps>) -> Stateful<Div> {
    let On {
        shelf,
        ladder,
        theme,
        ..
    } = on;
    let line = match by {
        Named::ByTheHead => div().flex().child(stands(on, app)),
        Named::ByThePane => named(on, app),
    };
    let mut groups = groups(on, app, cx).into_iter();
    let top = design::section(theme).child(line).children(groups.next());
    let offer = shelf.pack.offer(app).filter(|offer| !old_page::is(offer));
    let about = offer.map(|offer| {
        let words = div().text_type(ladder.secondary);
        design::section(theme)
            .child(heading("About", on))
            .child(words.child(offer.summary.clone()))
    });
    div()
        .id("apps-detail")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(top)
        .children(groups.map(|group| design::section(theme).child(group)))
        .children(about)
        .children(on_a_node(on, app, cx))
        .children(codes::section(on, app, cx))
}
