//! A feed's page: how it is read, what is in the way, what may be done about it, what is still to come
//! where its entries have dates, and what came.
use feeds_contract::{Feed, Headline};
use view::design::{self, Kind};
use view::prelude::*;
use view::{Div, Paged};

use super::Look;
use super::list::stands;
use super::parts::{Listed, Row, column, ink, pressed, refused, verbs};
use crate::{Feeds, Route, words};

pub(super) fn page(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let theme = look.theme;
    let stood = stands(feed, cx);
    let stood = design::announced(div().id("feed-stands"))
        .text_color(ink(&stood, theme))
        .child(stood.said);
    let of = feed.clone();
    let trouble = cx.timed(move |now| words::trouble(&of, now)).flatten();
    let of = feed.clone();
    let overflowed = cx.timed(move |now| words::overflowed(&of, now)).flatten();
    let overflowed = overflowed.map(|said| design::quiet(said, theme));
    let is_untroubled = feed.trouble.is_none();
    let is_new = feed.read.is_none() && is_untroubled && !feed.sample.0;
    let found = feed.found.0.as_ref().filter(|_| !is_untroubled);
    let found = found.map(|found| design::quiet(say!(read_at, address = &found.at), theme));
    let (who, of) = (view.named(feed.by), feed.clone());
    let followed = cx.timed(move |now| words::followed_by(&of, &who, now));
    column(look)
        .child(design::heading("feed-title", feed.name.clone(), 1, theme))
        .child(stood)
        .children(trouble)
        .when(is_new, |page| {
            page.child(say!(what_stands_there_is_no_news))
        })
        .when(waits_to_be_checked(feed), |page| {
            page.child(say!(check_what_came))
        })
        .children(overflowed)
        .child(design::quiet(feed.url.clone(), theme))
        .children(found)
        .child(design::quiet(followed.unwrap_or_default(), theme))
        .children(refused(view, look))
        .children(does(view, feed, look, cx))
        .children(coming_up(view, feed, look, cx))
        .child(design::section_head("feed-came", say!(what_came), look.ladder, theme).px_0())
        .child(came(view, feed, look, cx))
        .into_any_element()
}

/// Whether it was read by a description that nobody has said is right yet.
fn waits_to_be_checked(feed: &Feed) -> bool {
    feed.sample.0 && feed.trouble.is_none() && words::waits_for_its_page(feed).is_none()
}

/// What may be done about it: anyone may say that it reads right, and the rest is for whoever followed it.
fn does(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> Option<AnyElement> {
    if view.open.is_stopping {
        return Some(stops(view, feed, look, cx));
    }
    let checks = view.account.is_some() && waits_to_be_checked(feed);
    let confirms = checks.then(|| confirms(view, feed, look, cx));
    let verbs = match view.may_change(feed) {
        true => changes(view, feed, confirms, look, cx),
        false => verbs(look).child(confirms?),
    };
    Some(verbs.into_any_element())
}

fn confirms(
    view: &Feeds,
    feed: &Feed,
    look: Look,
    cx: &mut Context<Feeds>,
) -> impl IntoElement + use<> {
    let name = feed.name.clone();
    let right = pressed(cx, move |view, cx| view.reads_right(name.clone(), cx));
    let named = say!(it_reads_right);
    design::button("feed-confirm", named, look.ladder, look.theme, right)
        .kind(Kind::Primary)
        .busy(view.is_busy())
}

fn changes(
    view: &Feeds,
    feed: &Feed,
    confirms: Option<impl IntoElement>,
    look: Look,
    cx: &mut Context<Feeds>,
) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let name = feed.name.clone();
    let again = pressed(cx, move |view, cx| view.look_again(name.clone(), cx));
    let again = design::button("feed-again", say!(look_again), ladder, theme, again)
        .kind(Kind::Outline)
        .busy(view.is_busy());
    let again = feed.trouble.is_some().then_some(again);
    let of = feed.clone();
    let change = pressed(cx, move |view, cx| view.begin_to_change(&of, cx));
    let change = design::button("feed-change", say!(change), ladder, theme, change);
    let stop = pressed(cx, |view, cx| view.asks_to_stop(true, cx));
    let stop = design::button("feed-stop", say!(stop_following), ladder, theme, stop);
    verbs(look)
        .children(confirms)
        .children(again)
        .child(change.kind(Kind::Outline))
        .child(stop.kind(Kind::Quiet))
}

/// What came goes with the feed, so stopping is asked twice.
fn stops(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let name = feed.name.clone();
    let stop = pressed(cx, move |view, cx| view.stop(name.clone(), cx));
    let stop = design::button("feed-stop-yes", say!(stop_following), ladder, theme, stop)
        .kind(Kind::Danger)
        .busy(view.is_busy());
    let keep = pressed(cx, |view, cx| view.asks_to_stop(false, cx));
    let keep = design::button("feed-stop-no", say!(keep_following), ladder, theme, keep);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::quiet(say!(what_came_goes_with_it), theme))
        .child(verbs(look).child(stop).child(keep.kind(Kind::Quiet)))
        .into_any_element()
}

/// The next of its entries that take place or are due, for a feed that has such.
fn coming_up(
    view: &Feeds,
    feed: &Feed,
    look: Look,
    cx: &mut Context<Feeds>,
) -> Option<impl IntoElement> {
    let ahead = view.open.ahead.as_ref()?;
    if ahead.failed().is_none() && ahead.rows().is_empty() {
        return None;
    }
    let list = Listed {
        id: "feed-ahead-rows",
        more: "feed-ahead-more",
        named: say!(coming_up),
        none: say!(nothing_came_yet),
        held: |view| view.open.ahead.as_mut(),
        stands: |view| &mut view.open.stand_ahead,
        leads: |_| false,
        is_on_a_page: true,
    };
    let row = |head: &Headline, cx: &mut Context<Feeds>| entry("ahead", view, feed, head, cx);
    let rows = list.drawn(Some(ahead), &view.open.stand_ahead, row, look, cx);
    let head = design::section_head("feed-ahead", say!(coming_up), look.ladder, look.theme);
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(head.px_0())
            .child(rows),
    )
}

/// What came waits for what stands above it, which would push it down under whoever reads.
fn came(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let list = Listed {
        id: "feed-came-rows",
        more: "feed-came-more",
        named: say!(what_came),
        none: say!(nothing_came_yet),
        held: |view| view.open.came.as_mut(),
        stands: |view| &mut view.open.stand,
        leads: |_| false,
        is_on_a_page: true,
    };
    let row = |head: &Headline, cx: &mut Context<Feeds>| entry("entry", view, feed, head, cx);
    let ahead = view.open.ahead.as_ref();
    let is_above_known = !ahead.is_some_and(Paged::is_loading);
    let came = view.open.came.as_ref().filter(|_| is_above_known);
    list.drawn(came, &view.open.stand, row, look, cx)
}

fn entry(list: &str, view: &Feeds, feed: &Feed, head: &Headline, cx: &mut Context<Feeds>) -> Row {
    let route = Route::Entry(feed.name.clone(), head.n);
    Row {
        id: format!("{list}-{}", head.n),
        title: head.title.clone(),
        about: of_an_entry(head, cx),
        is_open: false,
        address: view.link_to(&route),
        press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
    }
}

fn of_an_entry(head: &Headline, cx: &mut Context<Feeds>) -> words::Said {
    let head = head.clone();
    let said = cx.timed(move |now| words::of_an_entry(&head, now));
    said.unwrap_or_default()
}
