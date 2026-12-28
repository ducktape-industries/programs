//! Every feed, the one opened last first, and the way to follow another.
use view::Paged;
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{Row, Rows, pressed};
use super::{LIST_W, Look, empty, parts};
use crate::{Feeds, Route, words};

pub(super) fn beside(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let new = pressed(cx, |view, cx| view.go(Route::New, cx));
    let new = design::button("feeds-new", say!(new_feed), look.ladder, look.theme, new);
    let new = new.kind(Kind::Outline);
    let has_an_account = view.account.is_some();
    let foot = div().flex().flex_col().p(design::space::BLOCK).child(new);
    let rows = div()
        .id("feeds-list")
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
        .when(has_an_account, |list| list.child(foot))
        .into_any_element()
}

pub(super) fn alone(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let feeds = view.feeds.as_ref();
    let has_none = feeds.is_some_and(|feeds| {
        let is_read = !feeds.is_loading() & feeds.failed().is_none();
        is_read & feeds.rows().is_empty()
    });
    match has_none {
        true => empty(
            "feeds-none",
            say!(nothing_is_followed_yet),
            say!(paste_address_of_calendar_list),
            look,
        ),
        false => rows(view, look, cx),
    }
}

/// The way to a new feed, in the title row of a phone.
pub(super) fn starts_one(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> Option<AnyElement> {
    view.account?;
    let new = pressed(cx, |view, cx| view.go(Route::New, cx));
    let plus = design::icon("plus", look.ladder.icon);
    let (ladder, theme) = (look.ladder, look.theme);
    let new = design::icon_button("feeds-new", plus, say!(new_feed), ladder, theme, new);
    Some(new.into_any_element())
}

fn to_come(look: Look) -> AnyElement {
    let rows = parts::to_come(look).rows(design::Lead::Nothing, design::placeholder::PAGE);
    rows.build().into_any_element()
}

fn rows(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let Some(feeds) = &view.feeds else {
        return to_come(look);
    };
    if let Some(refusal) = feeds.failed() {
        let why = words::unread(say!(feeds_did_not_read), &design::sentence(refusal));
        let retry = pressed(cx, |view, cx| reread(view.feeds.as_mut(), cx));
        return design::refused("feeds", why, look.ladder, look.theme, retry).into_any_element();
    }
    if feeds.is_loading() {
        return to_come(look);
    }
    let mut rows = Vec::new();
    for card in feeds.rows() {
        let feed = card.feed.clone();
        let id = feed.id;
        let title = feed.name.clone();
        let about = cx.timed(move |now| words::stands(&feed, now));
        rows.push(Row {
            id: id.to_string(),
            lead: None,
            title,
            about: about.unwrap_or_default(),
            is_open: view.route.feed() == Some(id),
            address: view.link_to(Route::Feed(id)),
            press: pressed(cx, move |view, cx| view.go(Route::Feed(id), cx)),
        });
    }
    let list = Rows {
        id: "feeds-rows",
        named: say!(feeds),
        goes_on: feeds.goes_on(),
        stands: |view| &mut view.stand,
    };
    let more = pressed(cx, |view, cx| more(view.feeds.as_mut(), cx));
    let names = ("feeds-more", say!(feeds_in_text));
    let more = design::show_more(feeds.further(), names, look.ladder, look.theme, more);
    div()
        .flex()
        .flex_col()
        .child(list.drawn(&view.stand, rows, look, cx))
        .children(more)
        .into_any_element()
}

pub(super) fn reread<T: PartialEq + Clone + 'static>(
    paged: Option<&mut Paged<T, Feeds>>,
    cx: &mut Context<Feeds>,
) {
    if let Some(paged) = paged {
        paged.reread(cx);
    }
}

pub(super) fn more<T: PartialEq + Clone + 'static>(
    paged: Option<&mut Paged<T, Feeds>>,
    cx: &mut Context<Feeds>,
) {
    if let Some(paged) = paged {
        paged.more(cx);
    }
}
