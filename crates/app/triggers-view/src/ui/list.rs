//! Every trigger that stands, each with how it stands: those that are met before the others.
use triggers_contract::Card;
use view::design;
use view::prelude::*;

use super::parts::{Listed, Row, pressed};
use super::{LIST_W, Look, empty};
use crate::{Route, Triggers, words};

/// Whether every trigger was read and there is none.
pub(super) fn has_none(view: &Triggers) -> bool {
    view.triggers.as_ref().is_some_and(|triggers| {
        let is_read = !triggers.is_loading() & triggers.failed().is_none();
        is_read & triggers.rows().is_empty()
    })
}

pub(super) fn none(look: Look) -> AnyElement {
    let (title, hint) = (say!(nothing_is_watched_yet), say!(tell_an_agent_to_notice));
    empty("triggers-none", title, hint, look)
}

pub(super) fn beside(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let rows = div()
        .id("triggers-list")
        .size_full()
        .overflow_y_scroll()
        .py(design::space::SM)
        .child(rows(view, look, cx));
    div()
        .flex_none()
        .w(LIST_W)
        .h_full()
        .bg(look.theme.sidebar)
        .child(rows)
        .into_any_element()
}

pub(super) fn alone(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    match has_none(view) {
        true => none(look),
        false => rows(view, look, cx),
    }
}

fn rows(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let list = Listed {
        id: "triggers-rows",
        more: "triggers-more",
        named: say!(triggers),
        held: |view| view.triggers.as_mut(),
        stands: |view| &mut view.stand,
        leads: |card| card.trigger.open.is_some(),
        refused: |why| say!(triggers_did_not_read, why),
    };
    let held = view.triggers.as_ref();
    list.drawn(held, &view.stand, |card, cx| row(view, card, cx), look, cx)
}

fn row(view: &Triggers, card: &Card, cx: &mut Context<Triggers>) -> Row {
    let id = card.trigger.id;
    Row {
        id: id.to_string(),
        title: card.trigger.terms.words.clone(),
        about: vec![stands(view, card, cx)],
        is_open: view.route.trigger() == Some(id),
        address: view.link_to(Route::Trigger(id)),
        press: Some(pressed(cx, move |view, cx| view.go(Route::Trigger(id), cx))),
    }
}

/// How a trigger stands, in a line.
pub(super) fn stands(view: &Triggers, card: &Card, cx: &mut Context<Triggers>) -> words::Said {
    let holder = card.last.as_ref().map(|last| view.holder(last));
    let holder = holder.unwrap_or_default();
    let ended = card.trigger.ended.map(|ended| view.named(ended.at.by));
    let ender = ended.unwrap_or_default();
    let card = card.clone();
    let said = cx.timed(move |now| words::stands(&card, &holder, &ender, now));
    said.unwrap_or_default()
}
