//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. It only reads.
mod firing;
mod list;
mod parts;
mod trigger;

use conversation::frame::{self, Given};
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::{Route, Time, Triggers};

const LIST_KEEPS: Rems = design::rem(422.);
const DETAIL_LEAST: Rems = design::rem(340.);
const DETAIL_WANTS: Rems = design::rem(492.);
const WIDE: Rems = design::rem(680.);
const CHECKED: Rems = design::rem(860.);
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
    view: &mut Triggers,
    window: &mut Window,
    cx: &mut Context<Triggers>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let rem = cx.rem_size();
    let pane = design::SidePane::after(
        DETAIL_LEAST.to_pixels(rem).into(),
        LIST_KEEPS.to_pixels(rem).into(),
    )
    .wants(DETAIL_WANTS.to_pixels(rem).into());
    let width = cx.measure(|size| size.width);
    let has_detail = view.route != Route::List;
    let docked = has_detail & !ladder.touch & pane.docks(width);
    let columns = match (ladder.touch, docked) {
        (true, _) => list::Columns::Phone,
        (_, true) => list::Columns::Compact,
        _ if width >= CHECKED.to_pixels(rem) => list::Columns::Checked,
        _ if width >= WIDE.to_pixels(rem) => list::Columns::Wide,
        _ => list::Columns::Compact,
    };
    let look = Look {
        ladder,
        theme: &theme,
        alone: !docked,
    };
    view.note_checked(!has_detail & columns.has_checked());
    let body = match docked {
        true => beside_the_list(view, pane, columns, look, cx),
        false => page_alone(view, columns, look, cx),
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
        .text_type(design::text::BODY)
        .when(look.alone & pops, |root| root.on_back(back))
        .children(nowhere)
        .child(body)
}

fn led_nowhere(view: &Triggers, look: Look, cx: &Context<Triggers>) -> Option<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

fn beside_the_list(
    view: &Triggers,
    pane: design::SidePane,
    columns: list::Columns,
    look: Look,
    cx: &mut Context<Triggers>,
) -> AnyElement {
    let list = list::shown(view, columns, look, cx);
    let list = pane.rest(div().h_full().child(list));
    let header = breadcrumb(view, look, cx);
    let opened = opened(view, look, cx);
    let side = div()
        .h_full()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(look.theme.border)
        .child(header)
        .child(detail("triggers-detail", view, opened).min_h_0());
    div()
        .size_full()
        .flex()
        .child(list)
        .child(pane.pane(side))
        .into_any_element()
}

fn breadcrumb(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let group = view
        .open
        .card()
        .ready()
        .and_then(Option::as_ref)
        .and_then(|card| card.filed.0.as_ref())
        .and_then(|filed| filed.group.as_deref());
    let number = view
        .route
        .trigger()
        .map(|id| say!(trigger_number, id))
        .unwrap_or_default();
    let title = match group {
        Some(group) => format!("{group} / {number}"),
        None => number,
    };
    let close = parts::pressed(cx, |view, cx| view.go(Route::List, cx));
    let close = design::icon_button(
        "triggers-close",
        design::icon("panel-right-close", ladder.icon),
        say!(close_detail),
        ladder,
        theme,
        close,
    );
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(design::quiet(title, theme).min_w_0().truncate())
        .child(close)
}

/// Where the open page stands. A conversation scrolls by itself.
fn detail(id: &'static str, view: &Triggers, opened: AnyElement) -> Stateful<Div> {
    let detail = div().id(id).flex_1().child(opened);
    match view.route {
        Route::Talk(_) => detail.flex().flex_col(),
        _ => detail.overflow_y_scroll(),
    }
}

fn page_alone(
    view: &Triggers,
    columns: list::Columns,
    look: Look,
    cx: &mut Context<Triggers>,
) -> AnyElement {
    // Under a pointer the pane's own tab says what this is: the list starts at its search, where
    // it stands too with a trigger open beside it.
    if view.route == Route::List && !look.ladder.touch {
        return div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(led_nowhere(view, look, cx))
            .child(list::shown(view, columns, look, cx))
            .into_any_element();
    }
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Triggers, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Triggers, _: &ClickEvent, _, cx| view.step_under(cx));
    let nav = match (view.route, view.visits.landed_on(depth)) {
        (Route::List, _) => design::Nav::Child,
        (route, false) => design::Nav::back_to(depth, title(route.under()), back),
        (route, true) => design::Nav::landed(depth, back, title(route.under()), under),
    };
    let body = match view.route {
        Route::List => list::shown(view, columns, look, cx),
        _ => {
            let opened = opened(view, look, cx);
            detail("triggers-page-body", view, opened)
                .min_h_0()
                .into_any_element()
        }
    };
    let (ladder, theme) = (look.ladder, look.theme);
    design::page("triggers-page", title(view.route), nav, ladder, theme)
        .over_content(led_nowhere(view, look, cx))
        .child(div().flex_1().min_h_0().flex().flex_col().child(body))
        .into_any_element()
}

fn title(route: Route) -> String {
    match route {
        Route::List => say!(triggers).to_owned(),
        Route::Trigger(id) => say!(trigger_number, id),
        Route::Firing((_, n)) => say!(alert_number, n),
        Route::Talk(_) => say!(conversation).to_owned(),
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
