//! What the view draws: the list beside the thing that is open, or one page at a time on a phone and in
//! a pane too narrow for both. It only reads.
mod form;
mod list;
mod thing;

use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::{Route, Tally};

const LIST_W: Rems = design::widths::SIDE;
const PAGE_KEEPS: Rems = design::rem(280.);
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

pub(crate) fn render(view: &Tally, window: &mut Window, cx: &mut Context<Tally>) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let one = cx.rem_size();
    let has_room = cx.measure(move |size| {
        let (list, page) = (LIST_W.to_pixels(one), PAGE_KEEPS.to_pixels(one));
        design::docks(size.width.into(), list.into(), page.into())
    });
    let look = Look {
        ladder,
        theme: &theme,
        alone: ladder.touch | !has_room,
    };
    let body = match look.alone {
        true => one_page(view, look, cx),
        false => beside_the_list(view, look, cx),
    };
    let leads_back = view.form.is_some() | view.visits.pops(view.route.depth());
    let back = cx.listener(|view: &mut Tally, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("tally")
        .role(Role::Group)
        .aria_label(say!(app_name))
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .when(look.alone & leads_back, |root| root.on_back(back))
        .child(body)
}

fn beside_the_list(view: &Tally, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    if list::is_empty(view) & (view.route == Route::List) & view.form.is_none() {
        return list::nothing_yet(look, cx);
    }
    let shown = list::shown(view, look);
    let page = match (&view.form, shown) {
        (Some(form), _) => form::page(view, form, look, cx),
        (None, Some(id)) => thing::page(view, id, look, cx),
        (None, None) => div().into_any_element(),
    };
    let page = scrolls("tally-page", page).h_full().min_w_0();
    let beside = div().size_full().min_h_0().flex();
    let beside = beside.child(list::beside(view, look, cx)).child(page);
    div()
        .size_full()
        .flex()
        .flex_col()
        .children(led_nowhere(view, look, cx))
        .child(beside)
        .into_any_element()
}

fn one_page(view: &Tally, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Tally, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Tally, _: &ClickEvent, _, cx| view.step_under(cx));
    let nav = match (view.route, view.visits.landed_on(depth)) {
        _ if view.form.is_some() => design::Nav::back(depth + 1, back),
        (Route::List, _) => design::Nav::Child,
        (_, false) => design::Nav::back(depth, back),
        (_, true) => design::Nav::landed(depth, back, say!(app_name), under),
    };
    let (title, body) = match (&view.form, view.route) {
        (Some(form), _) => (form::title(form), form::page(view, form, look, cx)),
        // what it is and not its name, which this row would cut short: the page says that in full
        (None, Route::Thing(id)) => (say!(a_thing), thing::page(view, id, look, cx)),
        (None, Route::List) => (say!(app_name), list::alone(view, look, cx)),
    };
    let page = design::page("tally-one", title, nav, look.ladder, look.theme)
        .over_content(led_nowhere(view, look, cx));
    let lists = view.form.is_none() & (view.route == Route::List) & !list::is_empty(view);
    let page = match lists {
        true => page.trailing(list::plus(look, cx)),
        false => page,
    };
    page.child(scrolls("tally-one-body", body).min_h_0())
        .into_any_element()
}

fn scrolls(id: &'static str, page: AnyElement) -> Stateful<Div> {
    div().id(id).flex_1().overflow_y_scroll().child(page)
}

fn led_nowhere(view: &Tally, look: Look, cx: &Context<Tally>) -> Option<Div> {
    view.visits
        .led_nowhere(|view| &mut view.visits, look.ladder, look.theme, cx)
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn pressed(
    cx: &mut Context<Tally>,
    does: impl Fn(&mut Tally, &mut Context<Tally>) + 'static,
) -> Press {
    Box::new(cx.listener(move |view: &mut Tally, _: &ClickEvent, _, cx| does(view, cx)))
}

/// A page's words and controls, one under the other.
fn column(look: Look) -> Div {
    let column = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(space::MD)
        .p(match look.alone {
            true => space::BLOCK,
            false => space::XL,
        });
    match look.ladder.touch {
        true => column,
        false => column.max_w(COLUMN),
    }
}

/// A page's buttons: beside each other on a computer, across the page on a phone.
fn verbs(look: Look) -> Div {
    let verbs = div().flex().gap(space::SM).pt(space::XS);
    match look.ladder.touch {
        true => verbs.flex_col().items_stretch(),
        false => verbs.flex_wrap().items_center(),
    }
}

/// Why the last thing asked for did not go through, over the buttons it is tried again by.
fn refused(view: &Tally, look: Look) -> Option<Stateful<Div>> {
    let why = view.refused.clone()?;
    let line = div().id("tally-refused").text_color(look.theme.danger);
    Some(design::alerted(line.child(why)))
}
