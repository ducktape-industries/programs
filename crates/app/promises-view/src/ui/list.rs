//! Every promise that is kept or proposed, the newest first, and the way to propose another.
use promises_contract::{Card, Stands};
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{Row, Rows, pressed};
use super::{LIST_W, Look, empty, parts, standing};
use crate::{Promises, Route, words};

/// Whether every promise was read and there is none.
pub(super) fn has_none(view: &Promises) -> bool {
    view.promises.as_ref().is_some_and(|promises| {
        let is_read = !promises.is_loading() & promises.failed().is_none();
        is_read & promises.rows().is_empty()
    })
}

pub(super) fn beside(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    let new = pressed(cx, |view, cx| view.go(Route::New, cx));
    let new = design::button(
        "promises-new",
        say!(new_promise),
        look.ladder,
        look.theme,
        new,
    );
    let new = new.kind(Kind::Outline);
    let foot = div().flex().flex_col().p(design::space::BLOCK).child(new);
    let rows = div()
        .id("promises-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .py(design::space::SM)
        .child(rows(view, look, cx));
    div()
        .flex_none()
        .w(LIST_W)
        .h_full()
        .flex()
        .flex_col()
        .bg(look.theme.sidebar)
        .child(rows)
        .when(view.account.is_some(), |list| list.child(foot))
        .into_any_element()
}

pub(super) fn alone(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    match has_none(view) {
        true => empty(
            "promises-none",
            say!(nothing_is_promised_yet),
            say!(say_what_should_stay_true),
            look,
        ),
        false => rows(view, look, cx),
    }
}

/// The way to a new promise, in the title row of a phone.
pub(super) fn starts_one(
    view: &Promises,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<AnyElement> {
    view.account?;
    let new = pressed(cx, |view, cx| view.go(Route::New, cx));
    let plus = design::icon("plus", look.ladder.icon);
    let (ladder, theme) = (look.ladder, look.theme);
    let new = design::icon_button("promises-new", plus, say!(new_promise), ladder, theme, new);
    Some(new.into_any_element())
}

fn to_come(look: Look) -> AnyElement {
    let rows = parts::to_come(look).rows(design::Lead::Nothing, design::placeholder::PAGE);
    rows.build().into_any_element()
}

fn rows(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    let Some(promises) = &view.promises else {
        return to_come(look);
    };
    if let Some(refusal) = promises.failed() {
        let why = say!(
            promises_did_not_read,
            why = design::clause(&design::sentence(refusal))
        );
        let retry = pressed(cx, |view, cx| {
            if let Some(promises) = &mut view.promises {
                promises.reread(cx);
            }
        });
        return design::refused("promises", why, look.ladder, look.theme, retry).into_any_element();
    }
    if promises.is_loading() {
        return to_come(look);
    }
    let rows = promises.rows().iter().map(|card| row(view, card, cx));
    let rows: Vec<Row> = rows.collect();
    let list = Rows {
        id: "promises-rows",
        named: say!(promises),
        goes_on: promises.goes_on(),
        stands: |view| &mut view.stand,
    };
    let more = pressed(cx, |view, cx| {
        if let Some(promises) = &mut view.promises {
            promises.more(cx);
        }
    });
    let names = ("promises-more", "promises");
    let more = design::show_more(promises.further(), names, look.ladder, look.theme, more);
    div()
        .flex()
        .flex_col()
        .child(list.drawn(&view.stand, rows, look, cx))
        .children(more)
        .into_any_element()
}

fn row(view: &Promises, card: &Card, cx: &mut Context<Promises>) -> Row {
    let promise = &card.promise;
    let id = promise.id;
    let about = match promise.stands() {
        Stands::Proposed => words::quiet(words::proposed_by(&view.named(promise.proposed.by))),
        Stands::Kept if promise.tally.counted == 0 => words::quiet(say!(nothing_counted_yet)),
        Stands::Kept => words::quiet(say!(kept)),
        Stands::Broken => {
            let since = card.broken.map(|broke| broke.since).unwrap_or_default();
            let holder = standing::holder(view, promise.task);
            let said = cx.timed(move |now| words::broken(since, &holder, now));
            words::bad(said.unwrap_or_default())
        }
        Stands::Ended => words::quiet(say!(kept_no_more)),
    };
    Row {
        id: id.to_string(),
        title: promise.terms.words.clone(),
        about,
        is_open: view.route.promise() == Some(id),
        address: view.link_to(Route::Promise(id)),
        press: Some(pressed(cx, move |view, cx| view.go(Route::Promise(id), cx))),
    }
}
