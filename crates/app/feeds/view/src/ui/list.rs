//! The feeds, all of them or those below a path, each with how it is read: those that are not read as
//! they should be, or wait for somebody, before the others.
use feeds_contract::Feed;
use view::Paged;
use view::design::{self, Kind, Stand};
use view::prelude::*;

use super::parts::{Listed, Row, pressed};
use super::{LIST_W, Look, empty};
use crate::{Feeds, Route, words};

/// Whether every feed was read and there is none.
pub(super) fn has_none(view: &Feeds) -> bool {
    view.feeds.as_ref().is_some_and(|feeds| {
        let is_read = !feeds.is_loading() & feeds.failed().is_none();
        is_read & feeds.rows().is_empty()
    })
}

pub(super) fn none(look: Look) -> AnyElement {
    let (title, hint) = (say!(nothing_is_followed_yet), say!(what_can_be_followed));
    empty("feeds-none", title, hint, look)
}

pub(super) fn beside(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let rows = div()
        .id("feeds-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .py(design::space::SM)
        .child(every(view, look, cx));
    let new = pressed(cx, |view, cx| view.begin_to_follow(cx));
    let new = design::button(
        "feeds-new",
        say!(follow_a_feed),
        look.ladder,
        look.theme,
        new,
    );
    let foot = div().flex().flex_col().p(design::space::BLOCK);
    let foot = foot.child(new.kind(Kind::Outline));
    let has_an_account = view.account.is_some();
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
    match has_none(view) {
        true => none(look),
        false => every(view, look, cx),
    }
}

/// The way to follow another, in the title row of a phone.
pub(super) fn follows_another(
    view: &Feeds,
    look: Look,
    cx: &mut Context<Feeds>,
) -> Option<AnyElement> {
    view.account?;
    let new = pressed(cx, |view, cx| view.begin_to_follow(cx));
    let plus = design::icon("plus", look.ladder.icon);
    let (ladder, theme) = (look.ladder, look.theme);
    let new = design::icon_button("feeds-new", plus, say!(follow_a_feed), ladder, theme, new);
    Some(new.into_any_element())
}

fn every(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let list = Listed {
        id: "feeds-rows",
        more: "feeds-more",
        named: say!(feeds),
        none: say!(nothing_is_followed_yet),
        held: |view| view.feeds.as_mut(),
        stands: |view| &mut view.stand,
        leads,
        is_on_a_page: false,
    };
    rows(
        view,
        (list, ""),
        (view.feeds.as_ref(), &view.stand),
        look,
        cx,
    )
}

/// The feeds below the path that is open.
pub(super) fn below(
    view: &Feeds,
    feeds: &Paged<Feed, Feeds>,
    look: Look,
    cx: &mut Context<Feeds>,
) -> AnyElement {
    let list = Listed {
        id: "feeds-below",
        more: "feeds-below-more",
        named: say!(feeds),
        none: say!(nothing_is_followed_yet),
        held: |view| view.open.feeds.as_mut(),
        stands: |view| &mut view.open.stand,
        leads,
        is_on_a_page: true,
    };
    rows(
        view,
        (list, "below-"),
        (Some(feeds), &view.open.stand),
        look,
        cx,
    )
}

fn leads(feed: &Feed) -> bool {
    words::is_given_up(feed) || feed.behind > 1 || feed.sample.0
}

/// The rows of a list, each called by its feed's name after what comes `before` it there.
fn rows(
    view: &Feeds,
    (list, before): (Listed<Feed>, &str),
    (held, stand): (Option<&Paged<Feed, Feeds>>, &Stand),
    look: Look,
    cx: &mut Context<Feeds>,
) -> AnyElement {
    let row = |feed: &Feed, cx: &mut Context<Feeds>| {
        let route = Route::Feed(feed.name.clone());
        let address = view.link_to(&route);
        Row {
            id: format!("{before}{}", feed.name),
            title: feed.name.clone(),
            about: stands(feed, cx),
            is_open: view.route.name() == Some(feed.name.as_str()),
            address,
            press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
        }
    };
    list.drawn(held, stand, row, look, cx)
}

/// How a feed is read, in a line.
pub(super) fn stands(feed: &Feed, cx: &mut Context<Feeds>) -> words::Said {
    let feed = feed.clone();
    let said = cx.timed(move |now| words::stands(&feed, now));
    said.unwrap_or_default()
}
