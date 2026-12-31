//! What stands beside the rows: one row with its fields, what is said about it and what was done to it, or
//! the talk about the whole table and its history.
use conversation::frame::{self, Given};
use tables_contract::sheet::Sheet;
use tables_contract::{Column, Kind};
use view::Rems;
use view::design::{self, Orientation, space};
use view::prelude::*;

use super::over::dropping;
use super::{Look, cell, fresh, grid, here};
use crate::at::{Among, At, Takes};
use crate::held::{Done, Shows, Side};
use crate::offers::Menu;
use crate::{Tables, words};

/// What the names of the fields take, by which every value begins at one edge.
const NAMES_W: Rems = design::rem(120.);

/// How high one field is.
fn field_h(look: Look) -> Rems {
    match look.ladder.touch {
        true => design::rem(48.),
        false => design::rem(36.),
    }
}

pub(super) fn title(view: &Tables, side: Side) -> String {
    match (side.row, side.shows) {
        (Some(row), _) => row_name(view, row),
        (None, Shows::Past) => say!(history).to_owned(),
        (None, _) => say!(comments_on, name = super::table::name(view)),
    }
}

/// A row by what its first column says.
pub(crate) fn row_name(view: &Tables, row: u64) -> String {
    let open = &view.open;
    let sheet = Sheet::of(open.columns.iter().chain(&open.gone), view.today);
    let cells = open.cells(row);
    let line = sheet.line(&cells);
    let name = open.columns.first().map(|column| line.shown(column.column));
    let name = name.filter(|name| !name.trim().is_empty());
    name.unwrap_or_else(|| say!(row_number, row))
}

pub(super) fn pane(view: &Tables, side: Side, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let head = (!look.alone).then(|| {
        let closes = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.step_back(cx));
        let glyph = design::icon("x", ladder.icon);
        let close = design::icon_button(
            "table-side-close",
            glyph,
            say!(close),
            ladder,
            theme,
            closes,
        );
        let title = design::heading("table-side-title", title(view, side), 1, theme);
        let menu = side.row.filter(|_| view.may_write()).map(Menu::Row);
        let menu = menu.map(|menu| {
            let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
                view.opens_menu(menu, click, window, cx);
            });
            let dots = design::icon("ellipsis", ladder.icon);
            let name = say!(more);
            let button = design::icon_button("table-row-menu", dots, name, ladder, theme, opens);
            dropping(view, menu, button.drops(view.has_open(menu)), cx)
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XS)
            .h(ladder.header)
            .pl(space::BLOCK)
            .pr(space::SM)
            .child(design::beside(div().truncate().child(title)).flex_1())
            .children(menu)
            .child(close)
    });
    let shows = side.row.map(|_| parts(side, look, cx));
    let body = match (side.row, side.shows) {
        (Some(row), Shows::Fields) => fields(view, row, look, cx),
        (_, Shows::Past) => past(view, look, cx),
        _ => talk(view, side.row),
    };
    div()
        .id("table-side")
        .size_full()
        .flex()
        .flex_col()
        .children(head)
        .children(shows)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(body),
        )
        .into_any_element()
}

/// What there is to see of a row, as the tabs over it.
fn parts(side: Side, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let all = [
        (Shows::Fields, "table-side-fields", say!(fields)),
        (Shows::Talk, "table-side-talk", say!(comments)),
        (Shows::Past, "table-side-past", say!(history)),
    ];
    let open = all.iter().position(|(shows, ..)| *shows == side.shows);
    let open = open.unwrap_or_default();
    let turns = move |view: &mut Tables, to: usize, cx: &mut Context<Tables>| {
        if let Some((shows, ..)) = all.get(to) {
            let side = Side {
                shows: *shows,
                ..side
            };
            view.commit(cx);
            view.shows(Some(side), cx);
        }
    };
    let moved = cx.processor(move |view: &mut Tables, to: usize, _, cx| turns(view, to, cx));
    let pressed = cx.listener(move |view: &mut Tables, press: &design::Press, _, cx| {
        turns(view, press.index, cx);
    });
    let bar = design::composite("table-side-shows", Role::TabList, say!(what_of_the_row))
        .orientation(Orientation::Horizontal)
        .active(open, all.len())
        .on_move(moved)
        .on_press(pressed);
    let items = bar.items();
    let tabs = all.into_iter().enumerate().map(|(at, (_, id, words))| {
        let tab = design::tab(id, words, at == open, ladder, theme, items.click(at));
        let tab = tab.when(!ladder.touch, |tab| tab.h_full());
        items.placed(at, tab, Role::Tab)
    });
    let tabs: Vec<_> = tabs.collect();
    let high = match ladder.touch {
        true => ladder.strip,
        false => design::rem(36.),
    };
    bar.build()
        .flex_none()
        .flex()
        .h(high)
        .px(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .children(tabs)
}

fn talk(view: &Tables, row: Option<u64>) -> AnyElement {
    let link = view
        .route
        .table()
        .and_then(|table| view.talk_link(table, row));
    let Some(link) = link else {
        return div().into_any_element();
    };
    let of = row.map_or("table-talk-all".to_owned(), |row| {
        format!("table-talk-{row}")
    });
    view::embed(SharedString::from(of), link)
        .body()
        .shares_layer()
        .given(frame::encode(&Given::default()))
        .w_full()
        .flex_1()
        .min_h_0()
        .into_any_element()
}

fn fields(view: &Tables, row: u64, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let is_here = view.open.rows.contains_key(&row);
    if !is_here {
        let coming = !view.open.is_whole();
        let said = match coming {
            true => say!(reading),
            false => say!(row_is_gone),
        };
        return div()
            .p(space::MD)
            .child(design::quiet(said, theme))
            .into_any_element();
    }
    let open = &view.open;
    let sheet = Sheet::of(open.columns.iter().chain(&open.gone), view.today);
    let cells = open.cells(row);
    let line = sheet.line(&cells);
    let fields = open.columns.iter().map(|column| {
        let is_here =
            |at: &At| (at.row, at.column, at.among) == (row, column.column, Among::Fields);
        let value_of = match open.at.as_ref().filter(|at| is_here(at)) {
            Some(at) => cell::written(view, at, column, look, cx).into_any_element(),
            None => field(view, row, column, &line, look, cx),
        };
        let writing = view.open.writing_in(row, column.column);
        let of = format!("table-field-{row}-{}", column.column);
        let writer = here::name(view, &writing, &of).map(|name| name.right_0());
        let sigma = matches!(column.kind, Kind::Calculates { .. });
        let sigma = sigma.then(|| design::icon("sigma", ladder.icon_row));
        let name = div()
            .flex_none()
            .w(NAMES_W)
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(div().min_w_0().truncate().child(column.name.clone()))
            .children(sigma);
        let name = div()
            .flex_none()
            .flex()
            .flex_col()
            .child(name)
            .children(cell::source_by_its_name(view, row, column, look, cx));
        let value = div().relative().flex_1().min_w_0().flex();
        let value = value.child(div().w_full().child(value_of)).children(writer);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XXS)
            .min_h(field_h(look))
            .border_b_1()
            .border_color(theme.border)
            .child(name)
            .child(value)
    });
    let fields: Vec<_> = fields.collect();
    div()
        .id("table-fields")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(space::BLOCK)
        .pb(space::XL)
        .children(fields)
        .into_any_element()
}

/// A field nobody here is writing in: a press writes in it.
fn field(
    view: &Tables,
    row: u64,
    column: &Column,
    line: &tables_contract::sheet::Line,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let number = column.column;
    let (said, drawn) = grid::drawn(view, row, column, line, (look, true));
    let lit = view.open.fresh.cell(row, number, cx);
    let writer = fresh::writer(view, lit, look).map(|name| name.right(space::SM));
    let enters = cx.listener(move |view: &mut Tables, _: &ClickEvent, window, cx| {
        view.enter((row, number), Among::Fields, false, window, cx);
        view.opens_what_it_takes(cx);
    });
    let hover = theme.hover;
    let writing = view.open.writing_in(row, number);
    let may_write = view.may_write();
    let is_right = words::stands_right(column);
    let is_picked = matches!(crate::at::takes(column), Takes::One) & may_write;
    let drops = is_picked.then(|| design::drop_mark(false, ladder.icon_row));
    let drops = drops.map(|mark| mark.text_color(theme.muted));
    let value = div()
        .id(SharedString::from(format!("table-field-{row}-{number}")))
        .aria_label(here::aloud(
            view,
            &writing,
            format!("{}: {said}", column.name),
        ))
        .w_full()
        .min_h(ladder.control)
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::SM)
        .py(space::XXS)
        .relative()
        .when(is_right, |value| value.justify_end().figures())
        .children(fresh::light(lit, theme))
        .children(here::edge(view, &writing))
        .child(drawn.when(!is_right, |drawn| drawn.flex_1()))
        .children(drops)
        .children(writer);
    let value = match may_write {
        true => {
            let value = value
                .role(Role::Button)
                .focusable()
                .hover(move |style| style.bg(hover))
                .on_click(enters);
            design::pressed_row(value, ladder).into_any_element()
        }
        false => value.role(Role::Group).into_any_element(),
    };
    let cell = view.open.cell(row, number);
    let is_odd = view.open.rulebook.is_unread(column, &cell);
    let why = is_odd.then(|| {
        let kind = words::kind(crate::form::KindIs::of(&column.kind)).to_owned();
        let why = div()
            .px(space::SM)
            .pb(space::XXS)
            .child(say!(not_read_as, kind));
        why.text_type(ladder.secondary).text_color(theme.warning)
    });
    let field = div().flex().flex_col().child(value).children(why);
    field.into_any_element()
}

/// What was done, newest first, each to be taken back.
fn past(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let Some(pages) = &view.open.past else {
        return div().into_any_element();
    };
    if let Some(refused) = pages.failed() {
        let side = view.open.side;
        let again = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.shows(side, cx);
        });
        let why = design::sentence(refused);
        return design::refused("table-past", why, ladder, theme, again).into_any_element();
    }
    let rows = pages
        .rows()
        .iter()
        .map(|change| done(view, change, look, cx));
    let rows: Vec<AnyElement> = rows.collect();
    let more = pages.goes_on().then(|| {
        let more = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(past) = &mut view.open.past {
                past.more(cx);
            }
        });
        design::button("table-past-more", say!(show_older), ladder, theme, more)
            .kind(design::Kind::Quiet)
            .busy(pages.is_reading_more())
    });
    let reading = pages
        .is_loading()
        .then(|| design::quiet(say!(reading), theme));
    div()
        .id("table-past")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(space::BLOCK)
        .pb(space::XL)
        .children(reading)
        .children(rows)
        .children(more)
        .into_any_element()
}

fn done(view: &Tables, of: &Done, look: Look, cx: &Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let change = &of.change;
    let (number, at) = (change.change, change.at);
    let who = view.named(change.by);
    let when = cx
        .timed(move |now| design::moment(at, now))
        .unwrap_or_default();
    let is_undone = change.taken_back.0.is_some();
    let columns = &view.open;
    let was = of.was.iter().filter_map(|(column, was)| {
        let all = columns.columns.iter().chain(&columns.gone);
        let column = all.into_iter().find(|of| of.column == *column)?;
        let column = column.name.clone();
        Some(match was.is_empty() {
            true => say!(column_was_empty, column),
            false => say!(column_was, column, was = said_before(view, was)),
        })
    });
    let was: Vec<String> = was.collect();
    let done = match was.is_empty() {
        true => vec![words::what(&change.what)],
        false => was,
    };
    let done = done
        .into_iter()
        .map(|done| div().text_type(ladder.body).child(done));
    let back = view.may_write() & !is_undone;
    let table = view.route.table().filter(|_| back);
    let back = table.map(|table| {
        let back = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.take_back(table, vec![number], false, cx);
        });
        let id = SharedString::from(format!("table-back-{number}"));
        design::button(id, say!(undo), ladder, theme, back).kind(design::Kind::Quiet)
    });
    let asked = change.from.clone().map(|link| {
        let id = SharedString::from(format!("table-asked-{number}"));
        design::open_button(id, say!(what_asked_for_it), link, ladder, theme)
            .kind(design::Kind::Quiet)
            .small()
            .flush()
    });
    let when = match is_undone {
        true => say!(when_and_undone, when),
        false => when,
    };
    let by = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(grid::face(view, change.by, look))
        .child(say!(who_and_when, who, when))
        .children(asked);
    let words = div().flex_1().min_w_0().flex().flex_col().gap(space::XS);
    div()
        .id(SharedString::from(format!("table-change-{number}")))
        .min_h(design::rem(64.))
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .py(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(words.children(done).child(by))
        .children(back)
        .into_any_element()
}

/// What a cell held, with a person by their name.
fn said_before(view: &Tables, was: &str) -> String {
    let is_a_mention = was.starts_with("<@");
    match tables_contract::sheet::person(was).filter(|_| is_a_mention) {
        Some(account) => view.named(account),
        None => was.to_owned(),
    }
}
