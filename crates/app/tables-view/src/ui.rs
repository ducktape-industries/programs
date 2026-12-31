//! What the view draws: every table, or the one that is open with what stands beside it, or a file that
//! is looked over before it is added, with menus and forms over any of them. It only reads.
mod against;
mod bar;
mod board;
mod calendar;
mod carried;
mod cell;
pub(crate) mod dots;
mod file;
mod fresh;
mod grid;
mod here;
mod list;
mod over;
mod phone;
pub(crate) mod screen;
mod side;
mod table;
mod told;

pub(crate) use side::row_name;
use tables_contract::{Cell, Column};
use view::design::{self, Ladder, SidePane};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::arranged::said as said_of;
use crate::offers::Menu;
use crate::{Route, Tables};

const SIDE_W: f32 = 460.;
/// The least it is of use at.
const SIDE_LEAST: f32 = 340.;
/// The least a list of columns is of use at beside something else.
const ROWS_KEEP: f32 = 420.;
/// Under this a list of columns shows too little of a row, and each row stands as two lines.
const TWO_LINES_BELOW: Rems = design::rem(560.);

/// What every part is drawn by.
#[derive(Clone, Copy)]
struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    /// One page at a time, and rows of two lines: a finger, or a pane too narrow for columns.
    alone: bool,
}

/// Whether rows are two lines each and one thing stands on the page, as under a finger and in a narrow
/// pane.
pub(crate) fn stands_alone(window: &Window, cx: &Context<Tables>) -> bool {
    let one = cx.rem_size();
    let is_narrow =
        cx.measure(move |size| f32::from(size.width) < f32::from(TWO_LINES_BELOW.to_pixels(one)));
    window.ladder().touch | is_narrow
}

pub(crate) fn render(
    view: &Tables,
    window: &mut Window,
    cx: &mut Context<Tables>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    if let Some(card) = view.in_its_card(ladder, cx) {
        return div().id("tables").w_full().child(card);
    }
    let look = Look {
        ladder,
        theme: &theme,
        alone: stands_alone(window, cx),
    };
    let body = match (&view.coming, view.route) {
        (Some(coming), _) => file::page(view, coming, look, cx),
        (None, Route::List) => list::page(view, look, cx),
        (None, _) => table::page(view, look, cx),
    };
    let goes_back = [
        view.over.is_some(),
        view.coming.is_some(),
        view.open.side.is_some(),
        view.visits.pops(view.route.depth()),
    ];
    let back = cx.listener(|view: &mut Tables, _: &BackEvent, _, cx| view.step_back(cx));
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, &theme, cx);
    let dropped = cx.listener(|view: &mut Tables, files: &Vec<Picked>, window, cx| {
        let own = tables_contract::sheet::money_of(&window.locale());
        view.takes_files(files.clone(), own, cx);
    });
    let body = div()
        .size_full()
        .flex()
        .flex_col()
        .children(nowhere)
        .child(div().flex_1().min_h_0().child(body))
        .children(said(view, look, cx));
    let (body, sheet) = over::over(view, body.into_any_element(), look, cx);
    div()
        .id("tables")
        .role(Role::Group)
        .aria_label(say!(tables))
        .relative()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .when(goes_back.contains(&true), |root| root.on_back(back))
        .when(view.may_write(), |root| root.on_file_drop(dropped))
        .child(body)
        .children(sheet)
}

/// A cell in words alone, whoever stands in it by name.
pub(crate) fn in_words(view: &Tables, column: &Column, cell: &Cell) -> String {
    match cell {
        Cell::Person(account) => view.named(*account),
        cell => said_of(&view.open.rulebook, column, cell),
    }
}

/// What came of what was done last, with a way to take it back and one to put it away.
fn said(view: &Tables, look: Look, cx: &Context<Tables>) -> Option<impl IntoElement + use<>> {
    let Look { ladder, theme, .. } = look;
    let said = view.said.as_ref()?;
    let redoes = said.redoes;
    let back = said.back.clone().map(|(table, changes)| {
        let back = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.take_back(table, changes.clone(), redoes, cx);
        });
        let words = if redoes { say!(redo) } else { say!(undo) };
        design::button("tables-said-back", words, ladder, theme, back)
            .kind(design::Kind::Quiet)
            .small()
    });
    let away = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.said = None;
        cx.notify();
    });
    let cross = design::icon("x", ladder.icon);
    let away = design::icon_button(
        "tables-said-away",
        cross,
        say!(put_away),
        ladder,
        theme,
        away,
    );
    let ground = match said.is_refusal {
        true => theme.danger_soft,
        false => theme.surface_raised,
    };
    let words = design::beside(div().child(said.words.clone())).flex_1();
    Some(
        div()
            .id("tables-said")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label(said.words.clone())
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::MD)
            .py(design::space::XS)
            .bg(ground)
            .border_t_1()
            .border_color(theme.border)
            .child(words)
            .children(back)
            .child(away),
    )
}

/// A page under a title and a way back, on a phone and in a narrow pane. What is done with the whole of it
/// opens from its title, for a phone draws a `···` of its own right after the page's buttons.
fn page_alone(
    view: &Tables,
    (title, drops): (String, Option<Menu>),
    trailing: Vec<AnyElement>,
    body: AnyElement,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.step_under(cx));
    let stands_over = view.coming.is_some() | (view.open.side.is_some() & (depth == 1));
    let nav = match (view.route, view.visits.landed_on(depth)) {
        _ if stands_over => design::Nav::back(depth + 1, back),
        (Route::List, _) => design::Nav::Child,
        (_, false) => design::Nav::back(depth, back),
        (Route::Row(..), true) => design::Nav::landed(depth, back, say!(table), under),
        (_, true) => design::Nav::landed(depth, back, say!(tables), under),
    };
    let page = design::page("tables-page", title, nav, look.ladder, look.theme);
    let page = match drops {
        Some(menu) => {
            let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
                view.opens_menu(menu, click, window, cx);
            });
            let name = match menu {
                Menu::Row(_) => say!(more),
                _ => say!(table_menu),
            };
            page.drops(name, view.has_open(menu), opens)
        }
        None => page,
    };
    let page = trailing
        .into_iter()
        .fold(page, |page, one| page.trailing(one));
    page.child(div().flex_1().min_h_0().w_full().child(body))
        .into_any_element()
}

fn side_pane() -> SidePane {
    SidePane::after(SIDE_LEAST, ROWS_KEEP).wants(SIDE_W)
}
