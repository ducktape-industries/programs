//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. It only reads.
mod firing;
mod list;
mod parts;
mod trigger;

use conversations_contract::frame::{self, Given};
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::{Route, Time, Triggers};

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
    view: &Triggers,
    window: &mut Window,
    cx: &mut Context<Triggers>,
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
    let back = cx.listener(|view: &mut Triggers, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("triggers")
        .role(Role::Group)
        .aria_label(say!(triggers))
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

fn led_nowhere(view: &Triggers, look: Look, cx: &Context<Triggers>) -> Option<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

fn beside_the_list(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let opened = match (view.route, list::has_none(view)) {
        (Route::List, true) => list::none(look),
        (Route::List, false) => empty(
            "triggers-pick",
            say!(pick_trigger),
            say!(how_it_stands_shows_here),
            look,
        ),
        _ => opened(view, look, cx),
    };
    div()
        .size_full()
        .flex()
        .child(list::beside(view, look, cx))
        .child(detail("triggers-detail", view, opened).h_full().min_w_0())
        .into_any_element()
}

/// Where the open page stands. A conversation scrolls by itself.
fn detail(id: &'static str, view: &Triggers, opened: AnyElement) -> Stateful<Div> {
    let detail = div().id(id).flex_1().child(opened);
    match view.route {
        Route::Talk(_) => detail.flex().flex_col(),
        _ => detail.overflow_y_scroll(),
    }
}

fn page_alone(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Triggers, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Triggers, _: &ClickEvent, _, cx| view.step_under(cx));
    let nav = match (view.route, view.visits.landed_on(depth)) {
        (Route::List, _) => design::Nav::Child,
        (_, false) => design::Nav::back(depth, back),
        (route, true) => design::Nav::landed(depth, back, title(route.under()), under),
    };
    let body = match view.route {
        Route::List => list::alone(view, look, cx),
        _ => opened(view, look, cx),
    };
    let (ladder, theme) = (look.ladder, look.theme);
    design::page("triggers-page", title(view.route), nav, ladder, theme)
        .over_content(led_nowhere(view, look, cx))
        .child(detail("triggers-page-body", view, body).min_h_0())
        .into_any_element()
}

fn title(route: Route) -> &'static str {
    match route {
        Route::List => say!(triggers),
        Route::Trigger(_) => say!(trigger),
        Route::Firing(_) => say!(time_it_was_met),
        Route::Talk(_) => say!(conversation),
    }
}

fn empty(id: &'static str, title: &str, hint: &str, look: Look) -> AnyElement {
    let (title, hint) = (title.to_owned(), hint.to_owned());
    design::empty_state(id, "siren", title, hint, look.ladder, look.theme).into_any_element()
}

/// The page that is open, over what it is read from: the trigger, and the time it was met.
fn opened(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let card = match held(view.open.card(), look, cx) {
        Ok(card) => card,
        Err(instead) => return instead,
    };
    let Some(time) = view.route.time() else {
        return trigger::page(view, card, look, cx);
    };
    let firing = match held(&view.open.firing, look, cx) {
        Ok(firing) => firing,
        Err(instead) => return instead,
    };
    match view.route {
        Route::Talk(_) => talk(view, time, look, cx),
        _ => firing::page(view, &card.trigger, firing, look, cx),
    }
}

/// What a page is of, or what is drawn until it is read, or where there is none.
fn held<'a, T>(
    read: &'a Reread<Option<T>>,
    look: Look,
    cx: &mut Context<Triggers>,
) -> Result<&'a T, AnyElement> {
    match (read.ready(), read.failed()) {
        (Some(Some(read)), _) => Ok(read),
        (Some(None), _) => Err(empty(
            "trigger-gone",
            say!(nothing_is_here),
            say!(nothing_has_this_number),
            look,
        )),
        (None, Some(refusal)) => {
            let why = design::sentence(refusal);
            let why = say!(this_did_not_read, why = design::clause(&why));
            let retry = parts::pressed(cx, |view, cx| view.read_open(cx));
            let refused = design::refused("trigger", why, look.ladder, look.theme, retry);
            Err(refused.into_any_element())
        }
        (None, None) => Err(parts::page_to_come(look)),
    }
}

/// The conversation of one time a trigger was met, under what it is about.
fn talk(view: &Triggers, time: Time, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let words = view.open.trigger().map(|trigger| &trigger.terms.words);
    let up = words.and_then(|words| parts::up(words, look, cx));
    let talk = view.talk_link(time).map(|link| {
        view::embed("trigger-talk", link)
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
