//! What stands beside the rows: one row with its fields, what is said about it and what was done to it, or
//! the talk about the whole table and its history.
use conversation::frame::{self, Given};
use tables_contract::Column;
use tables_contract::sheet::Sheet;
use view::design::{self, space};
use view::prelude::*;

use super::{Look, cell, fresh, grid, here};
use crate::at::{Among, At};
use crate::held::{Done, Shows, Side};
use crate::{Tables, words};

pub(super) fn title(view: &Tables, side: Side) -> String {
    match (side.row, side.shows) {
        (Some(row), _) => row_name(view, row),
        (None, Shows::Past) => say!(history).to_owned(),
        (None, _) => say!(comments).to_owned(),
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
        let title = design::heading("table-side-title", title(view, side), 2, theme);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XS)
            .h(ladder.header)
            .pl(space::MD)
            .pr(space::SM)
            .child(design::beside(div().child(title)).flex_1())
            .child(close)
    });
    let shows = side.row.map(|_| {
        let all = [Shows::Fields, Shows::Talk, Shows::Past];
        let picked = all.iter().position(|shows| *shows == side.shows);
        let choices = [
            ("table-side-fields", say!(fields)),
            ("table-side-talk", say!(comments)),
            ("table-side-past", say!(history)),
        ];
        let choices = choices.map(|(id, words)| (ElementId::Name(id.into()), words.into()));
        let picks = cx.processor(move |view: &mut Tables, at: usize, _, cx| {
            let shows = all[at];
            view.commit(cx);
            view.shows(Some(Side { shows, ..side }), cx);
        });
        let label = say!(what_of_the_row);
        let picker = design::segmented(
            "table-side-shows",
            label,
            ladder,
            theme,
            picked,
            choices,
            picks,
        );
        div()
            .flex_none()
            .px(space::MD)
            .pb(space::SM)
            .when(look.alone, |bar| bar.pt(space::SM))
            .child(picker)
    });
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
        let value = match open.at.as_ref().filter(|at| is_here(at)) {
            Some(at) => cell::written(view, at, column, look, cx).into_any_element(),
            None => field(view, row, column, &line, look, cx),
        };
        let writing = view.open.writing_in(row, column.column);
        let of = format!("table-field-{row}-{}", column.column);
        let writer = here::name(view, &writing, &of).map(|name| name.right_0());
        let value = div().relative().child(value).children(writer);
        let name = div()
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(design::icon(&words::column_icon(column), ladder.icon_row))
            .child(column.name.clone());
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(name)
            .child(value)
    });
    let fields: Vec<_> = fields.collect();
    let delete = view.may_write().then(|| {
        let deletes = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.deletes_row(row, cx);
        });
        design::button("table-delete-row", say!(delete_row), ladder, theme, deletes)
            .kind(design::Kind::Danger)
            .small()
    });
    div()
        .id("table-fields")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(space::MD)
        .px(space::MD)
        .pb(space::XL)
        .children(fields)
        .child(div().flex().children(delete))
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
    let (said, drawn) = grid::drawn(view, row, column, line, look);
    let lit = view.open.fresh.cell(row, number, cx);
    let writer = fresh::writer(view, lit, look).map(|name| name.right(space::SM));
    let enters = cx.listener(move |view: &mut Tables, _: &ClickEvent, window, cx| {
        view.enter((row, number), Among::Fields, false, window, cx);
        view.opens_what_it_takes(cx);
    });
    let hover = theme.hover;
    let writing = view.open.writing_in(row, number);
    let may_write = view.may_write();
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
        .px(space::SM)
        .border_1()
        .border_color(theme.border)
        .rounded(design::rem(6.))
        .relative()
        .children(fresh::light(lit, theme))
        .children(here::edge(view, &writing).map(|edge| edge.rounded(design::rem(5.))))
        .child(drawn)
        .children(writer);
    match may_write {
        true => {
            let value = value
                .role(Role::Button)
                .focusable()
                .hover(move |style| style.bg(hover))
                .on_click(enters);
            design::pressed_row(value, ladder).into_any_element()
        }
        false => value.role(Role::Group).into_any_element(),
    }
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
        .gap(space::SM)
        .px(space::MD)
        .pt(space::SM)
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
    let is_taken_back = change.taken_back.0.is_some();
    let what = words::what(&change.what);
    let head = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .child(grid::face(view, change.by, look))
        .child(design::beside(
            div().text_type(ladder.body).child(format!("{who} {what}")),
        ));
    let columns = &view.open;
    let was = of.was.iter().filter_map(|(column, was)| {
        let all = columns.columns.iter().chain(&columns.gone);
        let column = all.into_iter().find(|of| of.column == *column)?;
        let was = match was.is_empty() {
            true => say!(nothing_in_it).to_owned(),
            false => said_before(view, was),
        };
        Some(design::quiet(
            say!(column_was, column = column.name.clone(), was),
            theme,
        ))
    });
    let back = view.may_write() & !is_taken_back;
    let table = view.route.table().filter(|_| back);
    let back = table.map(|table| {
        let back = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.take_back(table, vec![number], cx);
        });
        let id = SharedString::from(format!("table-back-{number}"));
        design::button(id, say!(take_it_back), ladder, theme, back)
            .kind(design::Kind::Quiet)
            .small()
            .flush()
    });
    let asked = change.from.clone().map(|link| {
        let id = SharedString::from(format!("table-asked-{number}"));
        design::open_button(id, say!(what_asked_for_it), link, ladder, theme)
            .kind(design::Kind::Quiet)
            .small()
            .flush()
    });
    let when = match is_taken_back {
        true => say!(when_and_taken_back, when),
        false => when,
    };
    div()
        .id(SharedString::from(format!("table-change-{number}")))
        .flex_none()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .pb(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(head)
        .children(was)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(space::SM)
                .child(design::quiet(when, theme))
                .children(back)
                .children(asked),
        )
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
