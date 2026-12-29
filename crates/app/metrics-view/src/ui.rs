//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. It only reads.
mod figure;
mod line;
mod list;
mod moved;
mod parts;
mod program;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::{Metrics, Route};

const LIST_W: Rems = design::widths::SIDE;
const DETAIL_KEEPS: Rems = design::rem(280.);

const COLUMN: Rems = design::rem(720.);

/// What every part is drawn by.
#[derive(Clone, Copy)]
struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    alone: bool,
}

pub(crate) fn render(
    view: &Metrics,
    window: &mut Window,
    cx: &mut Context<Metrics>,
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
    let back = cx.listener(|view: &mut Metrics, _: &BackEvent, _, cx| view.step_back(cx));
    div()
        .id("metrics")
        .role(Role::Group)
        .aria_label(say!(metrics))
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

fn led_nowhere(view: &Metrics, look: Look, cx: &Context<Metrics>) -> Option<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

fn detail(id: &'static str, opened: AnyElement) -> Stateful<Div> {
    div().id(id).flex_1().overflow_y_scroll().child(opened)
}

fn beside_the_list(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let opened = match view.route {
        Route::List => moved::page(view, look, cx),
        _ => opened(view, look, cx),
    };
    div()
        .size_full()
        .flex()
        .child(list::beside(view, look, cx))
        .child(detail("metrics-detail", opened).h_full().min_w_0())
        .into_any_element()
}

fn called(view: &Metrics, route: &Route) -> String {
    let titled = |figure: &str| {
        let figure = view.kept.figure(figure).map(crate::words::title);
        figure.unwrap_or(say!(figure)).to_owned()
    };
    match route {
        Route::List => say!(metrics).to_owned(),
        Route::Moved => say!(moved_yesterday).to_owned(),
        Route::Program(program) => design::program_called(program),
        Route::Figure(figure) | Route::Thing(figure, _) => titled(figure),
    }
}

fn page_alone(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let depth = view.route.depth();
    let back = parts::pressed(cx, Metrics::step_back);
    let under = parts::pressed(cx, Metrics::step_under);
    let nav = match (depth, view.visits.landed_on(depth)) {
        (0, _) => design::Nav::Child,
        (_, false) => design::Nav::back(depth, back),
        (_, true) => {
            let over = called(view, &view.under());
            design::Nav::landed(depth, back, over, under)
        }
    };
    let body = match view.route {
        Route::List => list::alone(view, look, cx),
        _ => opened(view, look, cx),
    };
    let title = called(view, &view.route);
    design::page("metrics-page", title, nav, look.ladder, look.theme)
        .over_content(led_nowhere(view, look, cx))
        .child(detail("metrics-page-body", body).min_h_0())
        .into_any_element()
}

fn opened(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    match &view.route {
        Route::List | Route::Moved => moved::page(view, look, cx),
        Route::Program(program) => program::page(view, program, look, cx),
        Route::Figure(figure) | Route::Thing(figure, _) => figure::page(view, figure, look, cx),
    }
}
