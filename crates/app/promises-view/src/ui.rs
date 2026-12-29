//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. It only reads.
mod asking;
mod list;
mod parts;
mod promise;
mod standing;

use conversations_contract::frame::{self, Given};
use promises_contract::Stands;
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::{Promises, Route};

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

pub(crate) fn render(
    view: &Promises,
    window: &mut Window,
    cx: &mut Context<Promises>,
) -> Stateful<Div> {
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
    };
    let body = match look.alone {
        true => page_alone(view, look, cx),
        false => beside_the_list(view, look, cx),
    };
    let nowhere = (!look.alone).then(|| led_nowhere(view, look, cx)).flatten();
    let pops = view.visits.pops(view.route.depth());
    let back = cx.listener(|view: &mut Promises, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("promises")
        .role(Role::Group)
        .aria_label(say!(promises))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .when(look.alone & pops, |root| root.on_back(back))
        .children(nowhere)
        .child(body)
}

fn led_nowhere(view: &Promises, look: Look, cx: &Context<Promises>) -> Option<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

fn beside_the_list(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    let opened = match view.route {
        Route::List => nothing_open(view, look),
        _ => opened(view, look, cx),
    };
    div()
        .size_full()
        .flex()
        .child(list::beside(view, look, cx))
        .child(detail("promises-detail", view, opened).h_full().min_w_0())
        .into_any_element()
}

/// Where the open page stands. A conversation scrolls by itself.
fn detail(id: &'static str, view: &Promises, opened: AnyElement) -> Stateful<Div> {
    let detail = div().id(id).flex_1().child(opened);
    match view.route {
        Route::Talk(_) => detail.flex().flex_col(),
        _ => detail.overflow_y_scroll(),
    }
}

fn page_alone(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Promises, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Promises, _: &ClickEvent, _, cx| view.step_under(cx));
    let nav = match (view.route, view.visits.landed_on(depth)) {
        (Route::List, _) => design::Nav::Child,
        (_, false) => design::Nav::back(depth, back),
        (Route::New | Route::Promise(_), true) => {
            design::Nav::landed(depth, back, say!(promises), under)
        }
        (Route::Change(_) | Route::Talk(_), true) => {
            design::Nav::landed(depth, back, say!(promise), under)
        }
    };
    let title = match view.route {
        Route::List => say!(promises),
        Route::New => say!(new_promise),
        Route::Change(_) => say!(propose_change),
        Route::Promise(_) => say!(promise),
        Route::Talk(_) => say!(discuss),
    };
    let body = match view.route {
        Route::List => list::alone(view, look, cx),
        _ => opened(view, look, cx),
    };
    let trailing = match view.route {
        Route::List => list::starts_one(view, look, cx),
        _ => None,
    };
    let page = design::page("promises-page", title, nav, look.ladder, look.theme);
    let page = page.over_content(led_nowhere(view, look, cx));
    let page = match trailing {
        Some(control) => page.trailing(control),
        None => page,
    };
    page.child(detail("promises-page-body", view, body).min_h_0())
        .into_any_element()
}

fn nothing_open(view: &Promises, look: Look) -> AnyElement {
    match list::has_none(view) {
        true => empty(
            "promises-none",
            say!(nothing_is_promised_yet),
            say!(say_what_should_stay_true),
            look,
        ),
        false => empty(
            "promises-pick",
            say!(pick_promise),
            say!(how_it_stands_shows_here),
            look,
        ),
    }
}

fn empty(id: &'static str, title: &str, hint: &str, look: Look) -> AnyElement {
    let (title, hint) = (title.to_owned(), hint.to_owned());
    design::empty_state(id, "handshake", title, hint, look.ladder, look.theme).into_any_element()
}

fn opened(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    if view.route == Route::New {
        return asking::page(view, None, look, cx);
    }
    let card = view.open.card();
    match (card.ready(), card.failed()) {
        (Some(Some(card)), _) => match view.route {
            Route::Change(_) if card.promise.stands() != Stands::Ended => {
                asking::page(view, Some(&card.promise), look, cx)
            }
            Route::Talk(_) => talk(view, card.promise.id, &card.promise.terms.words, look, cx),
            _ => promise::page(view, card, look, cx),
        },
        (Some(None), _) => empty(
            "promise-gone",
            say!(no_promise_is_here),
            say!(nobody_proposed_one_by_this),
            look,
        ),
        (None, Some(refusal)) => {
            let why = say!(
                promise_did_not_read,
                why = design::clause(&design::sentence(refusal))
            );
            let retry = cx.listener(|view: &mut Promises, _: &ClickEvent, _, cx| {
                view.read_open(cx);
            });
            design::refused("promise", why, look.ladder, look.theme, retry).into_any_element()
        }
        (None, None) => parts::page_to_come(look),
    }
}

/// A promise's conversation, under the promise it is about.
fn talk(
    view: &Promises,
    promise: u64,
    said: &str,
    look: Look,
    cx: &mut Context<Promises>,
) -> AnyElement {
    let up = parts::up(said, look, cx);
    let talk = view.talk_link(promise).map(|link| {
        view::embed("promise-talk", link)
            .body()
            .given(frame::encode(&Given::default()))
            .w_full()
            .flex_1()
            .min_h_0()
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .children(up.map(|up| div().px(design::space::XL).child(up)))
        .children(talk)
        .into_any_element()
}
