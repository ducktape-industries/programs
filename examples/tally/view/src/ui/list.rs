//! The things, each with its note and its count: a list beside the open page, or a page of its own.
use tally_contract::Thing;
use view::design::{self, Kind, Presses, space};
use view::prelude::*;

use super::{LIST_W, Look, pressed};
use crate::{Route, Tally, row_of};

/// Whether every thing was read and there is none.
pub(super) fn is_empty(view: &Tally) -> bool {
    view.things.as_ref().is_some_and(|things| {
        let is_read = !things.is_loading() & things.failed().is_none();
        is_read & things.rows().is_empty()
    })
}

/// The thing whose page is drawn. Beside the list that is the first one until another is opened.
pub(super) fn shown(view: &Tally, look: Look) -> Option<u64> {
    let things = view.things.as_ref().filter(|_| !look.alone);
    let first = things.and_then(|things| things.rows().first());
    view.route.thing().or(first.map(|thing| thing.id))
}

pub(super) fn beside(view: &Tally, look: Look, cx: &mut Context<Tally>) -> impl IntoElement {
    let rows = div()
        .id("tally-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .py(space::SM)
        .child(rows(view, look, cx));
    let add = pressed(cx, |view, cx| view.begin_to_add(cx));
    let add = design::button("tally-add", say!(add_a_thing), look.ladder, look.theme, add)
        .kind(Kind::Outline);
    div()
        .flex_none()
        .w(LIST_W)
        .h_full()
        .flex()
        .flex_col()
        .bg(look.theme.sidebar)
        .child(rows)
        .child(div().flex().flex_col().p(space::BLOCK).child(add))
}

pub(super) fn alone(view: &Tally, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    match is_empty(view) {
        true => nothing_yet(look, cx),
        false => rows(view, look, cx),
    }
}

/// The way to add another, in the title row of a phone.
pub(super) fn plus(look: Look, cx: &mut Context<Tally>) -> impl IntoElement {
    let add = pressed(cx, |view, cx| view.begin_to_add(cx));
    let plus = design::icon("plus", look.ladder.icon);
    let (ladder, theme) = (look.ladder, look.theme);
    design::icon_button("tally-add", plus, say!(add_a_thing), ladder, theme, add)
}

/// The first screen of a network that has counted nothing: what this is for, and the one thing to do.
pub(super) fn nothing_yet(look: Look, cx: &mut Context<Tally>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let add = pressed(cx, |view, cx| view.begin_to_add(cx));
    let add = design::button("tally-add", say!(add_a_thing), ladder, theme, add);
    let (title, hint) = (say!(nothing_is_counted_yet), say!(what_can_be_counted));
    design::empty_state("tally-none", "clipboard-list", title, hint, ladder, theme)
        .child(div().mt(space::SM).child(add.kind(Kind::Primary)))
        .into_any_element()
}

fn rows(view: &Tally, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let things = view.things.as_ref();
    if let Some(refusal) = things.and_then(|things| things.failed()) {
        let why = design::sentence(refusal);
        let why = say!(things_did_not_read, why = design::clause(&why));
        let retry = pressed(cx, |view, cx| {
            if let Some(things) = &mut view.things {
                things.reread(cx);
            }
        });
        return design::refused("tally-things", why, ladder, theme, retry).into_any_element();
    }
    let Some(things) = things.filter(|things| !things.is_loading()) else {
        return design::coming("tally-reading", say!(reading), ladder, theme)
            .rows(design::Lead::Nothing, design::placeholder::ROWS)
            .build()
            .into_any_element();
    };
    let more = pressed(cx, |view, cx| {
        if let Some(things) = &mut view.things {
            things.more(cx);
        }
    });
    let names = ("tally-more", say!(app_name));
    let more = design::show_more(things.further(), names, ladder, theme, more);
    div()
        .flex()
        .flex_col()
        .child(walked(view, things.rows(), things.goes_on(), look, cx))
        .children(more)
        .into_any_element()
}

/// The rows, walked by the arrow keys from where the reader stands.
fn walked(
    view: &Tally,
    things: &[Thing],
    goes_on: bool,
    look: Look,
    cx: &mut Context<Tally>,
) -> impl IntoElement + use<> {
    let shown = shown(view, look);
    let held = things.iter().map(|thing| {
        let route = Route::Thing(thing.id);
        Presses::of(row_of(thing.id)).press(pressed(cx, move |view, cx| view.go(route, cx)))
    });
    let held = held.collect();
    let moved = cx.processor(|view: &mut Tally, stand: design::Stand, _, cx| {
        view.stand = stand;
        cx.notify();
    });
    let list = design::options("tally-rows", say!(app_name), &view.stand, held, moved);
    let (list, made) = design::partly(list, goes_on);
    let rows = things.iter().enumerate().map(|(at, thing)| {
        let is_shown = shown == Some(thing.id);
        let row = row(thing, look)
            .when(is_shown, |row| row.bg(look.theme.sidebar_raised))
            .when(made.is_lit(at), |row| row.bg(look.theme.hover));
        made.option(at, row, is_shown)
    });
    list.flex().flex_col().children(rows)
}

fn row(thing: &Thing, look: Look) -> view::Stateful<view::Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    let count = design::grouped(thing.count);
    let note = (!thing.note.is_empty()).then(|| thing.note.clone());
    let heard = [thing.name.clone(), count.clone()];
    let heard = design::heard(heard.into_iter().chain(note.clone()));
    let words = design::row_words(design::row_title(thing.name.clone(), ladder, theme))
        .children(note.map(|note| design::row_caption(note, ladder, theme)));
    design::row(SharedString::from(row_of(thing.id)), ladder, theme)
        .min_h(ladder.row_tall)
        .aria_label(heard)
        .child(words)
        .child(div().flex_none().figures().child(count))
}
