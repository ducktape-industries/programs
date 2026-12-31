//! What the view draws: the days in whichever way they are looked at, the event that is open beside
//! them, and the form, the menus and the sheets over both. It only reads.
mod agenda;
mod bar;
mod block;
mod find;
mod form;
mod here;
mod month;
mod over;
mod pasting;
mod picks;
mod plan;
mod side;
mod week;

pub(crate) use month::week_h;
pub(crate) use side::{comes, everyone_in, is_gone_to};
pub(crate) use week::Sight;

use view::design::{self, Ladder, SidePane, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::held::Span;
use crate::{Calendar, Route};

const SIDE_W: f32 = 340.;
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
        view.alone = look.alone;
        view.finds_its_place();
        view.held.sight.redraw();
        view.relaid.note(|relaid| !std::mem::replace(relaid, true));
    }
    let is_open = matches!(view.route, Route::Event(..));
    let mut hung = Hung {
        sheet: over::sheet(view, look, cx),
        menu: here::popup(view, look, cx),
    };
    let body = match (look.alone, view.form.is_some(), is_open) {
        (true, true, _) => form::page(view, look, cx),
        (true, false, true) => side::page(view, look, cx),
        _ => days(view, &mut hung, look, cx),
    };
    let goes_back = [
        view.over.is_some(),
        view.form.is_some(),
        view.visits.pops(view.route.depth()),
    ];
    let back = cx.listener(|view: &mut Calendar, _: &BackEvent, _, cx| view.step_back(cx));
    let finds = cx.listener(|view: &mut Calendar, _: &KeyDownEvent, window, cx| {
        view.begins_to_find(window, cx);
    });
    let body = here::over("calendar-here-over", body, hung.menu, cx);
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
        .on_shortcut(view::Shortcut::FIND, finds)
        .child(body)
        .child(view.along.drawn(cx))
        .children(hung.sheet)
}

fn dock(view: &Calendar, cx: &Context<Calendar>) -> Option<SidePane> {
    if !matches!(view.route, Route::Event(..)) {
        return None;
    }
    let keeps = LISTED_BELOW.to_pixels(cx.rem_size());
    let side = SidePane::after(SIDE_W, f32::from(keeps));
    cx.measure(move |size| side.docks(size.width))
        .then_some(side)
}

/// What is open over the page. An app draws it under every dialog that is open beside it, so an event
/// that lies over the days takes it into itself.
struct Hung {
    sheet: Option<AnyElement>,
    menu: Option<here::Popup>,
}

/// The days with the event that is open beside them or over them. They hang under one wrapper in
/// every case, so the host keeps what was scrolled while details come and go.
fn beside(
    view: &Calendar,
    (page, hung): (AnyElement, &mut Hung),
    dock: Option<SidePane>,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let holds = |page: AnyElement, label: String, over: Option<Div>| {
        design::over("calendar-side-over", label, page, over, look.theme)
    };
    if !matches!(view.route, Route::Event(..)) {
        return holds(page, String::new(), None).into_any_element();
    }
    let pane = side::body(view, look, cx);
    if let Some(side) = dock {
        let line = div()
            .flex()
            .flex_col()
            .h_full()
            .border_l_1()
            .border_color(look.theme.border)
            .child(pane);
        let page = holds(page, String::new(), None);
        let rest = div().h_full().min_w_0().child(page);
        return div()
            .size_full()
            .flex()
            .child(side.rest(rest))
            .child(side.pane(line))
            .into_any_element();
    }
    let closes = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.step_back(cx));
    let pane = here::over("calendar-event-over", pane, hung.menu.take(), cx);
    let pane = div().child(pane).children(hung.sheet.take());
    holds(page, view.open_title(), Some(pane))
        .on_dismiss(closes)
        .into_any_element()
}

fn days(
    view: &mut Calendar,
    hung: &mut Hung,
    look: Look,
    cx: &mut Context<Calendar>,
) -> AnyElement {
    let has_hours = matches!(view.span(), Span::Day | Span::Week) & !look.alone;
    // hours that stand go on standing while the days they turned to are read
    let keeps_hours = has_hours & view.held.sight.stands();
    let unread = unread(view, keeps_hours, look, cx);
    if unread.is_some() | !has_hours {
        // the host forgets where hours were scrolled to as they leave the screen
        view.held.sight.redraw();
    }
    let plain = |body| (body, dock(view, cx));
    let (body, side) = match unread {
        Some(unread) => plain(unread),
        None => match (look.alone, view.span()) {
            (true, Span::Day | Span::Week) => plain(agenda::list(view, look, cx)),
            (false, Span::Day | Span::Week) => week::hours(view, look, cx),
            (_, Span::Month) => plain(month::grid(view, look, cx)),
            (_, Span::Plan) => plain(plan::plans(view, look, cx)),
        },
    };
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
            .children(missing)
            .child(bar::turns(view, look, cx))
            .child(body);
        return page
            .over_content(said(view, look, cx))
            .child(div().flex_1().min_h_0().w_full().child(body))
            .into_any_element();
    }
    let page = div()
        .size_full()
        .flex()
        .flex_col()
        .child(bar::head(view, look, cx))
        .children(said(view, look, cx))
        .child(bar::whose(view, look, cx))
        .children(missing)
        .child(body)
        .into_any_element();
    beside(view, (page, hung), side, look, cx)
}

/// What is drawn in place of days that are not here: refused, or on their way where no hours stand that
/// say so themselves.
fn unread(
    view: &Calendar,
    keeps_hours: bool,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let refused = view.held.failed(view.window()).or(view.everybody.refused());
    if let Some(refused) = refused {
        let again = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.reads_all_again(cx);
        });
        let why = design::sentence(refused);
        let refused = design::refused("calendar", why, ladder, theme, again);
        return Some(refused.into_any_element());
    }
    (view.is_coming() & !keeps_hours).then(|| {
        let coming = design::coming("calendar-coming", say!(reading_the_days), ladder, theme);
        coming.said(3).build().into_any_element()
    })
}

/// What is said over the page: that a link led nowhere, else what came of what was done last, with
/// what undoes it. Both leave the calendar as it is, so nothing is lost with the line. It lies over
/// what comes next in the page, which is whose days these are and none of the days.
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
