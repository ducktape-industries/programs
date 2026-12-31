//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. A thing outside is no feed, so its page has no list beside it. It only
//! reads.
mod entry;
mod feed;
mod form;
mod list;
mod parts;
mod thing;

use feeds_contract::Thing;
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Paged, Rems};

use crate::open::Named;
use crate::{Feeds, Route};

pub(crate) use thing::is_linked_read;

const LIST_W: Rems = design::widths::SIDE;
const DETAIL_KEEPS: Rems = design::rem(280.);
/// How wide the open page's words and controls run.
const COLUMN: Rems = design::rem(560.);

/// What every part is drawn by.
#[derive(Clone, Copy)]
struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    /// One page at a time: a row over it leads back.
    alone: bool,
}

pub(crate) fn render(view: &Feeds, window: &mut Window, cx: &mut Context<Feeds>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    if let Some(card) = view.in_its_card(ladder, &theme, cx) {
        return card;
    }
    let one = cx.rem_size();
    let has_room = cx.measure(move |size| {
        let (keeps, side) = (LIST_W.to_pixels(one), DETAIL_KEEPS.to_pixels(one));
        design::docks(size.width.into(), keeps.into(), side.into())
    });
    let look = Look {
        ladder,
        theme: &theme,
        alone: ladder.touch | !has_room,
    };
    let body = match look.alone {
        true => page_alone(view, look, cx),
        false if view.route.is_a_thing() => opened(view, look, cx),
        false => beside_the_list(view, look, cx),
    };
    let nowhere = (!look.alone).then(|| led_nowhere(view, look, cx)).flatten();
    let goes_back = view.form.is_some() || (look.alone & view.visits.pops(view.route.depth()));
    let back = cx.listener(|view: &mut Feeds, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("feeds")
        .role(Role::Group)
        .aria_label(say!(feeds))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .when(goes_back, |root| root.on_back(back))
        .children(nowhere)
        .child(body)
        .into_any_element()
}

fn led_nowhere(view: &Feeds, look: Look, cx: &Context<Feeds>) -> Option<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

fn beside_the_list(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let opened = opened(view, look, cx);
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
    let nav = match (&view.route, view.visits.landed_on(depth)) {
        _ if view.form.is_some() => design::Nav::back(depth + 1, back),
        (Route::List, _) => design::Nav::Child,
        (_, false) | (Route::Thing(_), _) => design::Nav::back(depth, back),
        (route, true) => design::Nav::landed(depth, back, title(&route.under()), under),
    };
    let is_the_list = view.route == Route::List && view.form.is_none();
    let another = is_the_list.then(|| list::follows_another(view, look, cx));
    let named = match &view.form {
        Some(form) => form::title(form),
        None => title(&view.route),
    };
    let (ladder, theme) = (look.ladder, look.theme);
    let page = design::page("feeds-page", named, nav, ladder, theme);
    let page = page.over_content(led_nowhere(view, look, cx));
    let page = match another.flatten() {
        Some(another) => page.trailing(another),
        None => page,
    };
    let slides_by_itself = view.route.is_a_thing() && view.form.is_none();
    let body = div()
        .id("feeds-page-body")
        .flex_1()
        .min_h_0()
        .when(!slides_by_itself, |body| body.overflow_y_scroll())
        .child(opened(view, look, cx));
    page.child(body).into_any_element()
}

fn title(route: &Route) -> &'static str {
    match route {
        Route::List => say!(feeds),
        Route::Feed(_) => say!(feed),
        Route::Entry(..) => say!(entry),
        Route::Thing(_) => say!(link),
    }
}

fn empty(id: &'static str, title: &str, hint: &str, look: Look) -> AnyElement {
    let (title, hint) = (title.to_owned(), hint.to_owned());
    design::empty_state(id, "rss", title, hint, look.ladder, look.theme).into_any_element()
}

fn opened(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    if let Some(form) = &view.form {
        return form::page(view, form, look, cx);
    }
    match &view.route {
        Route::List if look.alone => list::alone(view, look, cx),
        Route::List if list::has_none(view) => list::none(look),
        Route::List => empty(
            "feeds-pick",
            say!(pick_a_feed),
            say!(what_came_shows_here),
            look,
        ),
        Route::Feed(name) => named(view, name, look, cx),
        Route::Entry(..) => entry(view, look, cx),
        Route::Thing(_) => a_thing(view, look, cx),
    }
}

fn a_thing(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let thing = &view.open.thing;
    match (thing.ready(), thing.failed()) {
        (Some(Some(thing)), _) => thing::page(view, thing, look, cx),
        (Some(None), _) => empty(
            "thing-gone",
            say!(nothing_here_links_it),
            say!(it_is_here_while_linked),
            look,
        ),
        (None, Some(refusal)) => refused(refusal, look, cx),
        (None, None) => parts::page_to_come(look),
    }
}

/// A thing in a link's card, under the lines that say what it is called and where it is.
pub(crate) fn thing_in_a_card(
    view: &Feeds,
    thing: &Thing,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Feeds>,
) -> AnyElement {
    let look = Look {
        ladder,
        theme,
        alone: true,
    };
    let page = thing.shown.as_ref().and_then(|shown| shown.page.read());
    let (about, picture) = page.map(|page| (page.about, page.picture)).unzip();
    let about = about
        .flatten()
        .map(|about| div().line_clamp(3).child(about));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(about)
        .children(
            picture
                .flatten()
                .map(|picture| thing::pictured(&picture, theme)),
        )
        .child(thing::linked(view, look, cx))
        .into_any_element()
}

/// The feed of this name, or those below it.
fn named(view: &Feeds, name: &str, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    match view.named_here() {
        Named::Coming => parts::page_to_come(look),
        Named::Refused(refusal) => refused(refusal, look, cx),
        Named::Nothing => empty(
            "feed-gone",
            say!(no_feed_is_here),
            say!(nobody_follows_one),
            look,
        ),
        Named::One(feed) => feed::page(view, feed, look, cx),
        Named::PathAbove(feeds) => above(view, name, feeds, look, cx),
    }
}

fn above(
    view: &Feeds,
    path: &str,
    feeds: &Paged<feeds_contract::Feed, Feeds>,
    look: Look,
    cx: &mut Context<Feeds>,
) -> AnyElement {
    let title = design::heading("feeds-path", path.to_owned(), 1, look.theme);
    parts::column(look)
        .child(title)
        .child(list::below(view, feeds, look, cx))
        .into_any_element()
}

fn entry(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let entry = &view.open.entry;
    match (entry.ready(), entry.failed()) {
        (Some(Some(entry)), _) => entry::page(view, entry, look, cx),
        (Some(None), _) => empty(
            "entry-gone",
            say!(nothing_is_here),
            say!(it_is_no_longer_kept),
            look,
        ),
        (None, Some(refusal)) => refused(refusal, look, cx),
        (None, None) => parts::page_to_come(look),
    }
}

fn refused(refusal: &Error, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let why = design::sentence(refusal);
    let why = say!(this_did_not_read, why = design::clause(&why));
    let retry = parts::pressed(cx, |view, cx| view.reread_open(cx));
    design::refused("feed", why, look.ladder, look.theme, retry).into_any_element()
}
