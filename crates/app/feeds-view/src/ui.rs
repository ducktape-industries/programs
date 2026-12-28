//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. It only reads.
mod check;
mod feed;
mod list;
mod parts;
mod picker;
mod settings;
mod thing;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{AnyElement, Div, Rems, Stateful};

use crate::{Feeds, Route, words};

const LIST_W: Rems = design::widths::SIDE;
const DETAIL_KEEPS: Rems = design::rem(280.);
/// How wide the open page's words and controls run.
const COLUMN: Rems = design::rem(560.);

/// What every part is drawn by.
#[derive(Clone, Copy)]
struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    /// One page at a time: its title stands in the row over it.
    alone: bool,
    year: u16,
}

pub(crate) fn render(view: &Feeds, window: &mut Window, cx: &mut Context<Feeds>) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let one = cx.rem_size();
    let has_room = cx.measure(move |size| {
        let (keeps, side) = (LIST_W.to_pixels(one), DETAIL_KEEPS.to_pixels(one));
        design::docks(size.width.into(), keeps.into(), side.into())
    });
    let look = Look {
        ladder,
        theme: &theme,
        alone: ladder.touch | !has_room,
        year: cx.timed(words::year).unwrap_or_default(),
    };
    let body = match look.alone {
        true => page_alone(view, look, cx),
        false => beside_the_list(view, look, cx),
    };
    let depth = view.route.depth();
    let pops = view.visits.pops(depth);
    let back = cx.listener(|view: &mut Feeds, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("feeds")
        .role(Role::Group)
        .aria_label(words::NAME)
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .when(look.alone & pops, |root| root.on_back(back))
        .child(body)
}

fn beside_the_list(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let opened = match view.route {
        Route::List => nothing_open(view, look),
        _ => opened(view, look, cx),
    };
    let detail = div()
        .id("feeds-detail")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .child(opened);
    div()
        .size_full()
        .flex()
        .child(list::beside(view, look, cx))
        .child(detail)
        .into_any_element()
}

fn page_alone(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Feeds, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Feeds, _: &ClickEvent, _, cx| view.step_under(cx));
    let nav = match (view.route, view.visits.landed_on(depth)) {
        (Route::List, _) => design::Nav::Child,
        (_, false) => design::Nav::back(depth, back),
        (Route::New | Route::Feed(_), true) => design::Nav::landed(depth, back, words::NAME, under),
        (Route::Settings(_) | Route::Thing(..), true) => {
            design::Nav::landed(depth, back, name(view), under)
        }
    };
    let title = match view.route {
        Route::List => words::NAME.to_owned(),
        Route::New => words::NEW.to_owned(),
        Route::Settings(_) => words::SETTINGS.to_owned(),
        Route::Feed(_) if view.open.draft.is_some() => words::IS_IT_RIGHT.to_owned(),
        Route::Feed(_) | Route::Thing(..) => name(view),
    };
    let body = match view.route {
        Route::List => list::alone(view, look, cx),
        _ => opened(view, look, cx),
    };
    let trailing = match view.route {
        Route::List => list::starts_one(view, look, cx),
        Route::Feed(_) => feed::opens_settings(view, look, cx),
        Route::New | Route::Settings(_) | Route::Thing(..) => None,
    };
    let page = design::page("feeds-page", title, nav, look.ladder, look.theme);
    let page = match trailing {
        Some(control) => page.trailing(control),
        None => page,
    };
    let body = div()
        .id("feeds-page-body")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(body);
    page.child(body).into_any_element()
}

/// The open feed's name, or this program's until it is read.
fn name(view: &Feeds) -> String {
    let feed = view.open.feed();
    match feed {
        Some(_) if view.open.is_new() => words::NEW.to_owned(),
        Some(feed) => feed.name.clone(),
        None => words::NAME.to_owned(),
    }
}

fn nothing_open(view: &Feeds, look: Look) -> AnyElement {
    let feeds = view.feeds.as_ref();
    let has_none = feeds.is_some_and(|feeds| {
        let is_read = !feeds.is_loading() & feeds.failed().is_none();
        is_read & feeds.rows().is_empty()
    });
    match has_none {
        true => empty("feeds-none", words::NONE_YET, words::NONE_YET_HINT, look),
        false => empty("feeds-pick", words::PICK, words::PICK_HINT, look),
    }
}

fn empty(id: &'static str, title: &str, hint: &str, look: Look) -> AnyElement {
    let (title, hint) = (title.to_owned(), hint.to_owned());
    design::empty_state(id, "rss", title, hint, look.ladder, look.theme).into_any_element()
}

fn opened(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    if view.route == Route::New {
        return feed::new(view, look, cx);
    }
    let card = view.open.card();
    match (card.ready(), card.failed()) {
        (Some(Some(card)), _) => match view.route {
            Route::Settings(_) => settings::page(view, &card.feed, look, cx),
            Route::Thing(..) => thing::page(view, &card.feed, look, cx),
            Route::List | Route::New | Route::Feed(_) => feed::page(view, card, look, cx),
        },
        (Some(None), _) => empty("feed-gone", words::NO_FEED, words::NO_FEED_HINT, look),
        (None, Some(refusal)) => {
            let why = words::unread(words::FEED_UNREAD, &design::sentence(refusal));
            let retry = cx.listener(|view: &mut Feeds, _: &ClickEvent, _, cx| {
                view.read_open(cx);
            });
            design::refused("feed", why, look.ladder, look.theme, retry).into_any_element()
        }
        (None, None) => parts::page_to_come(look),
    }
}
