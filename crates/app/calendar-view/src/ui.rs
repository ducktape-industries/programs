//! What the view draws: the days in whichever way they are looked at, the event that is open beside
//! them, and the form, the menus and the sheets over both. It only reads.
mod agenda;
mod bar;
mod block;
mod form;
mod month;
mod over;
mod pasting;
mod picks;
mod plan;
mod side;
mod week;

pub(crate) use side::{comes, everyone_in};
pub(crate) use week::top_of_name;

use view::design::{self, Ladder, SidePane, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::held::Span;
use crate::{Calendar, Route};

const SIDE_W: f32 = 340.;
/// The least the days are of use at beside something else.
const DAYS_KEEP: f32 = 620.;
/// Under this seven days beside each other can't be read, and they stand under each other.
const LISTED_BELOW: Rems = design::rem(640.);

/// What every part is drawn by.
#[derive(Clone, Copy)]
struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    /// One page at a time and the days as a list: a finger, or a pane too narrow for hours.
    alone: bool,
}

/// A reader can bring even the last line of a list to the middle, clear of the bottom corners.
fn list_end() -> Stateful<Div> {
    div()
        .id("calendar-list-end")
        .flex_none()
        .h(view::relative(0.5))
}

/// The names over a scrolling grid leave the same edge for its bar as the rows below them.
fn columns(look: Look) -> Stateful<Div> {
    div()
        .id("calendar-columns")
        .flex_none()
        .flex()
        .pr(design::bar_room(look.ladder.touch))
}

pub(crate) fn render(
    view: &mut Calendar,
    window: &mut Window,
    cx: &mut Context<Calendar>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    if let Some(card) = view.in_its_card(ladder, cx) {
        return div().id("calendar").w_full().child(card);
    }
    let one = cx.rem_size();
    let is_narrow =
        cx.measure(move |size| f32::from(size.width) < f32::from(LISTED_BELOW.to_pixels(one)));
    let look = Look {
        ladder,
        theme: &theme,
        alone: ladder.touch | is_narrow,
    };
    if view.alone != look.alone {
        // a list shows other days than a week does
        view.alone = look.alone;
        view.held.is_turned();
        view.read_days(cx);
    }
    let view = &*view;
    let is_open = matches!(view.route, Route::Event(..));
    let body = match (look.alone, view.form.is_some(), is_open) {
        (true, true, _) => form::page(view, look, cx),
        (true, false, true) => side::page(view, look, cx),
        (false, _, true) => beside(view, look, cx),
        _ => days(view, look, cx),
    };
    let goes_back = [
        view.over.is_some(),
        view.form.is_some(),
        view.visits.pops(view.route.depth()),
    ];
    let back = cx.listener(|view: &mut Calendar, _: &BackEvent, _, cx| view.step_back(cx));
    let sheet = over::sheet(view, look, cx);
    div()
        .id("calendar")
        .role(Role::Group)
        .aria_label(say!(calendar))
        .relative()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(look.ladder.body)
        .when(goes_back.contains(&true), |root| root.on_back(back))
        .child(body)
        .child(view.along.drawn(cx))
        .children(sheet)
}

/// The days with the event that is open beside them.
fn beside(view: &Calendar, look: Look, cx: &mut Context<Calendar>) -> AnyElement {
    let page = days(view, look, cx);
    let pane = side::body(view, look, cx);
    let docks = cx.measure(|size| side_pane().docks(size.width));
    if docks {
        let line = div()
            .flex()
            .flex_col()
            .h_full()
            .border_l_1()
            .border_color(look.theme.border)
            .child(pane);
        let rest = div().h_full().min_w_0().child(page);
        return div()
            .size_full()
            .flex()
            .child(side_pane().rest(rest))
            .child(side_pane().pane(line))
            .into_any_element();
    }
    let closes = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.step_back(cx));
    let pane = div().child(pane);
    design::over(
        "calendar-side-over",
        view.open_title(),
        page,
        Some(pane),
        look.theme,
    )
    .on_dismiss(closes)
    .into_any_element()
}

fn side_pane() -> SidePane {
    SidePane::after(SIDE_W, DAYS_KEEP).wants(SIDE_W)
}

fn days(view: &Calendar, look: Look, cx: &mut Context<Calendar>) -> AnyElement {
    let body = match unread(view, look, cx) {
        Some(unread) => unread,
        None => match (look.alone, view.span()) {
            (true, Span::Day | Span::Week) => agenda::list(view, look, cx),
            (false, Span::Day | Span::Week) => week::hours(view, look, cx),
            (_, Span::Month) => month::grid(view, look, cx),
            (_, Span::Plan) => plan::plans(view, look, cx),
        },
    };
    let asks = bar::which_clock(view, look, cx);
    let missing = bar::missing(view, look);
    let body = div().flex_1().min_h_0().child(body);
    if look.alone {
        let page = design::page(
            "calendar-page",
            bar::title(view, look),
            design::Nav::Child,
            look.ladder,
            look.theme,
        );
        let actions = bar::actions(view, look, cx);
        let page = actions
            .into_iter()
            .fold(page, |page, one| page.trailing(one));
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .children(asks)
            .children(missing)
            .child(bar::turns(look, cx))
            .child(body);
        return page
            .over_content(said(view, look, cx))
            .child(div().flex_1().min_h_0().w_full().child(body))
            .into_any_element();
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(bar::head(view, look, cx))
        .child(bar::whose(view, look, cx))
        .children(asks)
        .children(missing)
        .children(said(view, look, cx))
        .child(body)
        .into_any_element()
}

/// What is drawn in place of days that are not here: on their way, or refused.
fn unread(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let refused = view
        .held
        .failed()
        .or(view.everybody.refused())
        .or(view.clocks.refused());
    if let Some(refused) = refused {
        let again = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.reads_all_again(cx);
        });
        let why = design::sentence(refused);
        let refused = design::refused("calendar", why, ladder, theme, again);
        return Some(refused.into_any_element());
    }
    view.held.is_coming().then(|| {
        let coming = design::coming("calendar-coming", say!(reading_the_days), ladder, theme);
        coming.build().into_any_element()
    })
}

/// What is said over the page: that a link led nowhere, else what came of what was done last, with
/// what undoes it. Both leave the calendar as it is, so nothing is lost with the line.
fn said(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx);
    if nowhere.is_some() {
        return nowhere;
    }
    let said = view.said.as_ref()?;
    let back = (!said.back.is_empty()).then(|| {
        let back = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.puts_it_back(cx);
        });
        design::button("calendar-said-back", say!(put_it_back), ladder, theme, back)
            .kind(design::Kind::Quiet)
            .small()
    });
    let ground = match said.is_refusal {
        true => theme.danger_soft,
        false => theme.surface_raised,
    };
    let goes = cx.listener(|view: &mut Calendar, _: &(), _, cx| {
        view.said = None;
        cx.notify();
    });
    let line = |put_away: design::PutAway| {
        let cross = design::icon("x", ladder.icon);
        let id = "calendar-said-away";
        let away = design::icon_button(id, cross, say!(put_away), ladder, theme, put_away);
        let words = design::beside(div().child(said.words.clone())).flex_1();
        div()
            .id("calendar-said-line")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label(said.words.clone())
            .flex()
            .items_center()
            .gap(space::SM)
            .px(space::MD)
            .py(space::XS)
            .bg(ground)
            .border_b_1()
            .border_color(theme.border)
            .child(words)
            .children(back)
            .child(away)
    };
    let words = said.words.clone();
    Some(design::goes_over_content(
        "calendar-said",
        words,
        theme,
        goes,
        line,
    ))
}
