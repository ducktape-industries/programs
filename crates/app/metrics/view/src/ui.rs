//! What the view draws: the list beside the page that is open, or one of them at a time on a phone
//! and in a pane too narrow for both, where the dashboards and the list stand under tabs.
mod dashboard;
mod figure;
mod line;
mod list;
mod moved;
mod over;
mod parts;
mod program;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::{Metrics, Route, words};

const LIST_W: Rems = design::widths::SIDE;
const DETAIL_KEEPS: Rems = design::rem(280.);

const COLUMN: Rems = design::rem(720.);
const WIDE: Rems = design::rem(1120.);
const CHART: Rems = design::rem(300.);
const COLUMNS: usize = 2;

/// What every part is drawn by.
#[derive(Clone, Copy)]
struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    alone: bool,
    columns: usize,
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
    let alone = ladder.touch | !has_room;
    let columns = cx.measure(move |size| {
        let list = match alone {
            true => Pixels::ZERO,
            false => LIST_W.to_pixels(one),
        };
        let fit = f32::from(size.width - list) / f32::from(CHART.to_pixels(one));
        (fit as usize).clamp(1, COLUMNS)
    });
    let look = Look {
        ladder,
        theme: &theme,
        alone,
        columns,
    };
    let body = match look.alone {
        true => page_alone(view, look, cx),
        false => beside_the_list(view, look, cx),
    };
    let body = over::under_a_menu(view, body, look, cx);
    let sheet = over::sheet(view, look, cx);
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
        .text_type(design::text::BODY)
        .when(look.alone & pops, |root| root.on_back(back))
        .children(nowhere)
        .child(div().flex_1().min_h_0().child(body))
        .children(sheet)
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
    let opened = opened(view, look, cx);
    div()
        .size_full()
        .flex()
        .child(list::beside(view, look, cx))
        .child(detail("metrics-detail", opened).h_full().min_w_0())
        .into_any_element()
}

fn called(view: &Metrics, route: &Route) -> String {
    let titled = |figure: &str| {
        let figure = view.kept.figure(figure).map(words::title);
        figure.unwrap_or(say!(figure)).to_owned()
    };
    match route {
        Route::List => say!(metrics).to_owned(),
        Route::Dashboard(_) => {
            let open = view.dashboard().map(words::dashboard);
            open.unwrap_or(say!(metrics)).to_owned()
        }
        Route::Figures => say!(all_figures).to_owned(),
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
    let is_the_list = match view.route {
        Route::Figures => true,
        Route::List => view.has_no_dashboard(),
        _ => false,
    };
    let body = match is_the_list {
        true => list::alone(view, look, cx),
        false => opened(view, look, cx),
    };
    let is_front = depth == 0;
    let title = match is_front {
        true => say!(metrics).to_owned(),
        false => called(view, &view.route),
    };
    let fronts = is_front.then(|| fronts(view, look, cx));
    design::page("metrics-page", title, nav, look.ladder, look.theme)
        .over_content(led_nowhere(view, look, cx))
        .children(fronts)
        .child(detail("metrics-page-body", body).min_h_0())
        .into_any_element()
}

fn fronts(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Stateful<Div> {
    let dashboards = view.dashboards().iter();
    let dashboards = dashboards.map(|one| {
        let route = Route::Dashboard(one.dashboard);
        (words::dashboard(one).to_owned(), route)
    });
    let figures = (say!(all_figures).to_owned(), Route::Figures);
    let fronts: Vec<(String, Route)> = dashboards.chain([figures]).collect();
    let open = view
        .dashboard()
        .map(|open| Route::Dashboard(open.dashboard));
    let open = open.unwrap_or(Route::Figures);
    let shown = fronts.iter().position(|(_, route)| *route == open);
    let shown = shown.unwrap_or_default();
    let routes: Vec<Route> = fronts.iter().map(|(_, route)| route.clone()).collect();
    let (moved, pressed) = (routes.clone(), routes);
    let bar = design::composite("metrics-fronts", Role::TabList, say!(metrics))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(shown, fronts.len())
        .on_move(
            cx.processor(move |view: &mut Metrics, index: usize, _, cx| {
                view.go(moved[index].clone(), cx);
            }),
        )
        .on_press(
            cx.listener(move |view: &mut Metrics, press: &design::Press, _, cx| {
                view.go(pressed[press.index].clone(), cx);
            }),
        );
    let items = bar.items();
    let tabs = fronts
        .into_iter()
        .enumerate()
        .map(|(index, (said, route))| {
            let id = SharedString::from(format!("metrics-front-{}", route.key()));
            let (ladder, theme) = (look.ladder, look.theme);
            let tab = design::tab(id, said, index == shown, ladder, theme, items.click(index));
            items.placed(index, tab.flex_none(), Role::Tab)
        });
    design::strip(bar.build(), look.ladder, look.theme).children(tabs.collect::<Vec<_>>())
}

fn opened(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    match &view.route {
        Route::List if view.has_no_dashboard() => moved::page(view, look, cx),
        Route::List | Route::Dashboard(_) => dashboard::page(view, look, cx),
        Route::Figures | Route::Moved => moved::page(view, look, cx),
        Route::Program(program) => program::page(view, program, look, cx),
        Route::Figure(figure) | Route::Thing(figure, _) => figure::page(view, figure, look, cx),
    }
}
