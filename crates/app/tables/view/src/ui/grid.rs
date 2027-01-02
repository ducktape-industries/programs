//! The rows in columns: the names of the columns over them, a line each, heads where they are grouped,
//! an empty line to begin a row in, and what the columns come to under them.
use std::ops::Range;

use tables_contract::pick::is_empty;
use tables_contract::sheet::{Line as Worked, Sheet};
use tables_contract::{Cell, Column, ColumnEdit, Total};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Hsla, Rems, Stateful};

use super::{Look, cell, dots, fresh, here};
use crate::across::Across;
use crate::arranged::{Head, Line, said};
use crate::at::{Among, At, GRID};
use crate::form::{Form, KindIs};
use crate::offers::{Menu, Opener};
use crate::{Tables, words};

const LINE_H: Rems = design::rem(32.);
/// What the bar that scrolls across lies on, under the last line.
const BAR_H: Rems = space::SM;
const FOOT_H: Rems = design::rem(40.);
pub(super) const NUMBER_W: f64 = 48.;
const ADD_W: f64 = 44.;
const NARROWEST: f32 = 56.;
const WIDEST: f32 = 640.;
/// How far a key makes a column wider or narrower.
const STEP_W: f32 = 16.;

fn width(view: &Tables, column: &Column) -> f64 {
    let dragged = view.open.dragged.filter(|(of, _)| *of == column.column);
    if let Some((_, width)) = dragged {
        return width.into();
    }
    if let Some(width) = column.width {
        return width.into();
    }
    match KindIs::of(&column.kind) {
        KindIs::Text => 180.,
        KindIs::Number | KindIs::Percent | KindIs::Time | KindIs::YesNo => 104.,
        KindIs::Money | KindIs::Date | KindIs::Calculates => 128.,
        KindIs::Choice | KindIs::Person => 144.,
        KindIs::File | KindIs::Link => 200.,
    }
}

/// Why no row can be shown, with a way back to what is saved.
pub(super) fn refused(view: &Tables, look: Look, cx: &Context<Tables>) -> Option<AnyElement> {
    let why = view.open.arranged.refused.clone()?;
    let undo = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.open.asks.puts_back();
        view.asks_otherwise(cx);
    });
    let refused = design::refused("table-asked", why, look.ladder, look.theme, undo);
    Some(refused.into_any_element())
}

pub(super) fn grid(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let (ladder, theme) = (*look.ladder, *look.theme);
    if let Some(refused) = refused(view, look, cx) {
        return refused;
    }
    let columns = view.open.shown();
    let widths: f64 = columns.iter().map(|column| width(view, column)).sum();
    let whole = design::rem(NUMBER_W + widths + ADD_W);
    let count = view.open.arranged.lines.len();
    let (line, at) = view.open.lit;
    let last = columns.len().saturating_sub(1);
    let walked = design::composite(GRID, Role::Grid, super::table::name(view))
        .active(line, count)
        .cells(at)
        .track_scroll(&view.open.scroll)
        .on_move(cx.processor(|view: &mut Tables, line: usize, window, cx| {
            view.open.lit.0 = line;
            view.stands_on_the_lit(window, cx);
        }))
        .on_move_cell(cx.processor(
            move |view: &mut Tables, step: design::CellStep, window, cx| {
                view.open.lit.1 = step.land(view.open.lit.1, last);
                let shown = view.open.shown();
                if let Some(column) = shown.get(view.open.lit.1).map(|column| column.column) {
                    view.shows_column(column, cx);
                }
                view.stands_on_the_lit(window, cx);
            },
        ))
        .on_press(
            cx.listener(|view: &mut Tables, press: &design::Press, window, cx| {
                view.presses(press.index, press.cell, window, cx);
            }),
        );
    let items = walked.items();
    let lines = cx.processor(move |view: &mut Tables, range: Range<usize>, _, cx| {
        let look = Look {
            ladder: &ladder,
            theme: &theme,
            alone: false,
        };
        view.open.sees(&range);
        let open = &view.open;
        let sheet = Sheet::of(open.columns.iter().chain(&open.gone), view.today);
        range
            .map(|at| line_of(view, at, &sheet, &items, look, cx))
            .collect::<Vec<AnyElement>>()
    });
    let lines = uniform_list("table-lines", count, lines)
        .track_scroll(&view.open.scroll)
        .flex_1()
        .min_h_0();
    let walked = walked.build();
    let ringed = match count {
        0 => design::focus_shown(walked, &theme, |style| style),
        _ => walked.focus_visible(|style| style),
    };
    let lie = cx.listener(|view: &mut Tables, rows: &Bounds<Pixels>, _, cx| {
        view.laid_out(rows, Across::rows_lie_in, cx);
        view.shows_what_came(cx);
    });
    let seen = cx.listener(|view: &mut Tables, pane: &Bounds<Pixels>, _, cx| {
        view.laid_out(pane, Across::is_seen_in, cx);
    });
    let across = ringed
        .relative()
        .w(whole)
        .min_w_full()
        .h_full()
        .flex()
        .flex_col()
        .child(design::lies("table-all-across").on_bounds(lie))
        .child(names(view, &columns, look, cx))
        .child(lines)
        .child(foot(view, &columns, look, cx));
    let scrolled = div()
        .id("table-across")
        .flex_1()
        .min_h_0()
        .track_scroll(&view.open.across.scroll)
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .child(across);
    let has_rows = view.open.table().is_some_and(|table| table.rows > 0);
    let no_match = super::table::nothing(view, look, cx).filter(|_| has_rows);
    let no_match = no_match.map(|none| {
        let under_the_first = LINE_H * 3.;
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(under_the_first)
            .child(none)
    });
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(design::lies("table-seen-across").on_bounds(seen))
        .child(scrolled)
        .children(no_match)
        .child(under_the_rows(view, look, cx))
        .into_any_element()
}

/// How many rows are shown, in the corner under them, where it stays as the columns are scrolled.
fn under_the_rows(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let measured = cx.listener(|view: &mut Tables, count: &Bounds<Pixels>, _, cx| {
        view.laid_out(count, Across::count_lies_in, cx);
    });
    div()
        .id("table-count")
        .absolute()
        .left_0()
        .bottom(BAR_H)
        .h(design::rem(31.))
        .flex()
        .items_center()
        .px(space::BLOCK)
        .bg(theme.background)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(counted(view))
        .child(design::lies("table-count-across").on_bounds(measured))
}

/// Where each column stands, with the row numbers included in the first. Scrolling to a cell and
/// showing its total use the same edges.
fn spans<'a>(
    view: &'a Tables,
    columns: &'a [&'a Column],
    cx: &App,
) -> impl Iterator<Item = Range<Pixels>> + 'a {
    let one = f64::from(f32::from(cx.rem_size())) / design::ROOT;
    let mut end = NUMBER_W;
    let mut left = px(0.);
    columns.iter().map(move |column| {
        end += width(view, column);
        let right = px((end * one) as f32);
        let span = left..right;
        left = right;
        span
    })
}

fn fits(room: &Option<Range<Pixels>>, span: &Range<Pixels>) -> bool {
    room.as_ref()
        .is_some_and(|room| (room.start <= span.start) & (span.end <= room.end))
}

impl Tables {
    /// Scrolling moves the totals with the rows. Only redraw when one comes wholly into sight or leaves it.
    fn laid_out(
        &mut self,
        bounds: &Bounds<Pixels>,
        put: fn(&mut Across, &Bounds<Pixels>),
        cx: &mut Context<Self>,
    ) {
        let across = &mut self.open.across;
        let foot = across.room(true);
        let groups = across.room(false);
        put(across, bounds);
        let new_foot = across.room(true);
        let new_groups = across.room(false);
        if (foot == new_foot) & (groups == new_groups) {
            return;
        }
        let grouped = !self.open.arranged.heads.is_empty();
        let columns = self.open.shown();
        let totals = spans(self, &columns, cx).zip(&columns).skip(1);
        let mut totals = totals.filter(|(_, column)| column.total != Total::None);
        let changed = totals.any(|(span, _)| {
            let foot_changed = fits(&foot, &span) != fits(&new_foot, &span);
            let group_changed = fits(&groups, &span) != fits(&new_groups, &span);
            foot_changed | (grouped & group_changed)
        });
        if changed {
            cx.notify();
        }
    }

    fn stands(&self, column: u32, cx: &App) -> Option<Range<Pixels>> {
        let shown = self.open.shown();
        let place = shown.iter().position(|of| of.column == column)?;
        spans(self, &shown, cx).nth(place)
    }

    /// Brings a column into sight.
    pub(crate) fn shows_column(&mut self, column: u32, cx: &App) {
        self.open.across.comes = None;
        if let Some(span) = self.stands(column, cx) {
            self.open.across.shows(span.start, span.end);
        }
    }

    /// Brings a column that was added here into sight, once the rows are as wide as it makes them.
    pub(crate) fn shows_what_came(&mut self, cx: &mut Context<Self>) {
        let comes = self.open.across.comes;
        let stands = comes.and_then(|column| self.stands(column, cx));
        let is_laid = stands.is_some_and(|span| self.open.across.reaches(span.end));
        if let Some(column) = comes.filter(|_| is_laid) {
            self.shows_column(column, cx);
            cx.notify();
        }
    }
}

fn names(
    view: &Tables,
    columns: &[&Column],
    look: Look,
    cx: &Context<Tables>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let heads = columns.iter().map(|column| {
        let number = column.column;
        let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(Menu::Column(number), click, window, cx);
        });
        let is_right = words::stands_right(column);
        let sorted = view.open.asks.now.sorted_by(number);
        let sorted = sorted.map(|down| {
            let icon = if down { "arrow-down" } else { "arrow-up" };
            design::icon(icon, ladder.icon_row).text_color(theme.foreground)
        });
        let name = div().min_w_0().truncate().child(column.name.clone());
        let (hover, ink) = (theme.hover, theme.foreground);
        let is_open = view.has_open(Menu::Column(number));
        let name = div()
            .id(SharedString::from(format!("table-column-{number}")))
            .role(Role::Button)
            .aria_label(column.name.clone())
            .focusable()
            .aria_has_popup(view::accesskit::HasPopup::Menu)
            .size_full()
            .flex()
            .when(is_right, Styled::flex_row_reverse)
            .items_center()
            .gap(space::XXS)
            .px(space::SM)
            .hover(move |style| style.bg(hover))
            .when(is_open, |name| name.bg(hover).text_color(ink))
            .on_click(opens)
            .child(name)
            .children(sorted);
        let width = width(view, column);
        let edge = view.may_write().then(|| edge(column, width as f32, cx));
        div()
            .id(SharedString::from(format!("table-head-{number}")))
            .role(Role::ColumnHeader)
            .relative()
            .flex_none()
            .w(design::rem(width))
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .child(name)
            .children(view.tells_where(Menu::Column(number), Opener::Button, cx))
            .children(edge)
    });
    let heads: Vec<_> = heads.collect();
    let add = view.may_write().then(|| {
        let add = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
            let form = Form::new_column(None, window);
            view.opens_form(form, window, cx);
        });
        let plus = design::icon("plus", ladder.icon);
        design::icon_button(
            "table-add-column",
            plus,
            say!(new_column),
            ladder,
            theme,
            add,
        )
    });
    div()
        .id("table-names")
        .role(Role::Row)
        .flex_none()
        .flex()
        .items_center()
        .h(LINE_H)
        .bg(theme.surface)
        .text_type(ladder.secondary)
        .font_weight(design::weight::MEDIUM)
        .text_color(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(div().flex_none().w(design::rem(NUMBER_W)))
        .children(heads)
        .children(add)
}

/// The edge of a column's head, dragged to make it wider or narrower.
fn edge(column: &Column, width: f32, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let number = column.column;
    let one = f32::from(cx.rem_size()) / design::ROOT as f32;
    let fits = |width: f32| width.clamp(NARROWEST, WIDEST);
    let dragged = cx.listener(move |view: &mut Tables, by: &(Pixels, Pixels), _, cx| {
        view.open.dragged = Some((number, fits(width + f32::from(by.0) / one)));
        cx.notify();
    });
    let keeps = |view: &mut Tables, number: u32, width: f32, cx: &mut Context<Tables>| {
        let edit = ColumnEdit::Width(Some(width.round() as u16));
        view.edits(number, edit, cx);
    };
    let released = cx.listener(move |view: &mut Tables, _: &(), _, cx| {
        if let Some((number, width)) = view.open.dragged {
            keeps(view, number, width, cx);
        }
    });
    let stepped = cx.listener(move |view: &mut Tables, event: &KeyDownEvent, _, cx| {
        let by = match event.keystroke.key.as_str() {
            "left" => -STEP_W,
            "right" => STEP_W,
            _ => return,
        };
        let to = fits(width + by);
        view.open.dragged = Some((number, to));
        keeps(view, number, to, cx);
        cx.notify();
    });
    let name = say!(width_of, column = column.name.clone());
    let zone = div().w(design::rem(9.)).h_full();
    let handle = resize_handle(ElementId::Name(format!("table-edge-{number}").into()), zone)
        .on_drag(dragged)
        .on_release(released)
        .role(Role::Splitter)
        .aria_label(name)
        .aria_orientation(design::Orientation::Vertical)
        .focusable()
        .on_key_down(stepped);
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(design::rem(-5.))
        .child(handle)
}

fn line_of(
    view: &Tables,
    at: usize,
    sheet: &Sheet,
    items: &design::Items,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    match view.open.arranged.lines.get(at) {
        None => div().h(LINE_H).into_any_element(),
        Some(Line::Head(head)) => match view.open.arranged.heads.get(*head) {
            Some(head) => head_line(view, at, head, items, look, cx),
            None => div().h(LINE_H).into_any_element(),
        },
        Some(Line::Row { row, n }) => row_line(view, (at, *row, Some(*n)), sheet, items, look, cx),
        Some(Line::New) => {
            let row = view.sends.draft();
            row_line(view, (at, row, None), sheet, items, look, cx)
        }
    }
}

fn head_line(
    view: &Tables,
    at: usize,
    head: &Head,
    items: &design::Items,
    look: Look,
    cx: &App,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let columns = view.open.shown();
    let first = columns.first().map_or(0., |column| width(view, column));
    let folds = if head.is_folded {
        "chevron-right"
    } else {
        "chevron-down"
    };
    let named = head_words(view, &head.is, &head.said, look);
    let count = say!(rows_count, count = head.rows as u64);
    let label = div()
        .flex_none()
        .w(design::rem(NUMBER_W + first))
        .flex()
        .items_center()
        .gap(space::XS)
        .pl(space::BLOCK)
        .child(design::icon(folds, ladder.icon_row).text_color(theme.muted))
        .child(named)
        .child(
            div()
                .flex_none()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(count),
        );
    let totals = totals(view, &columns, Some(head), look, cx);
    let line = div()
        .id(SharedString::from(format!("table-group-{}", head.said)))
        .aria_label(head_aloud(view, &head.is, &head.said))
        .aria_expanded(!head.is_folded)
        .w_full()
        .h(LINE_H)
        .flex()
        .items_center()
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .child(label)
        .children(totals);
    items
        .cell(at, view.open.lit.1, line, Role::GridCell)
        .into_any_element()
}

/// What the rows under a head have in common, as its reader says it.
fn head_name(view: &Tables, is: &Cell, said: &str) -> String {
    let headed = view.open.asks.now.headed_by();
    let every = headed.and_then(|(_, every)| every);
    let column = headed.and_then(|(column, _)| view.open.column(column));
    let is_date =
        column.is_some_and(|column| matches!(column.kind, tables_contract::Kind::Date { .. }));
    let column = column.filter(|_| every.is_none());
    let by_rule = column.and_then(|column| view.open.rulebook.shown(column, is));
    match (is, by_rule) {
        (cell, _) if is_empty(cell) => say!(nothing_in_it).to_owned(),
        (Cell::Text(_), _) if is_date => say!(no_date_given, said = said.to_owned()),
        (_, Some(shown)) => shown,
        (Cell::Person(account), None) => view.named(*account),
        (Cell::Day(day), None) => words::days(day.day, every),
        (_, None) => said.to_owned(),
    }
}

/// What the list of a kind somebody made calls the value the rows under a head share.
fn called(view: &Tables, said: &str) -> Option<String> {
    let (column, _) = view.open.asks.now.headed_by()?;
    let made = view.open.column(column)?.made()?;
    let offered = made.offers.into_iter().find(|offer| offer.value == said);
    offered?.says
}

/// The same for whoever hears it, to whom a rule that draws dots says nothing: what the list calls the
/// value then, or the value.
pub(super) fn head_aloud(view: &Tables, is: &Cell, said: &str) -> String {
    let name = head_name(view, is, said);
    match name.contains(char::is_alphanumeric) {
        true => name,
        false => called(view, said).unwrap_or_else(|| said.to_owned()),
    }
}

/// The same with the face of whoever it is, or beside what a rule shows what its list calls it.
pub(super) fn head_words(view: &Tables, is: &Cell, said: &str, look: Look) -> Div {
    let named = head_name(view, is, said);
    let called = called(view, said).filter(|called| *called != named);
    let called = called.map(|called| design::quiet(called, look.theme));
    let headed = view.open.asks.now.headed_by();
    let column = headed.and_then(|(column, _)| view.open.column(column));
    let is_odd = column.is_some_and(|column| view.open.rulebook.is_unread(column, is));
    let face = match is {
        Cell::Person(account) => Some(face(view, *account, look)),
        is => column.and_then(|column| dots::dot(column, is, look.theme)),
    };
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(space::XS)
        .children(face)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_type(look.ladder.label)
                .when(is_odd, |words| warning(words, look.theme))
                .child(named),
        )
        .children(called)
}

fn warning(words: Div, theme: &Theme) -> Div {
    words
        .px(space::XXS)
        .rounded(design::rem(3.))
        .bg(theme.warning_soft)
}

pub(super) fn face(view: &Tables, account: u64, look: Look) -> Div {
    let wearer = view.accounts.faces().of(account);
    design::face(wearer, look.ladder.avatar_inline, look.theme)
}

/// What a column comes to, right under its cells. A sum is what one expects there, so only what is
/// something else says which it is.
fn total_cell(view: &Tables, column: &Column, total: &str, look: Look) -> Div {
    let is_right = words::stands_right(column);
    let cell = div()
        .flex_none()
        .w(design::rem(width(view, column)))
        .px(space::SM)
        .border_r_1()
        .border_color(Hsla::transparent_black())
        .flex()
        .gap(space::XS)
        .when(is_right, Styled::justify_end)
        .text_type(look.ladder.label)
        .figures();
    if total.is_empty() {
        return cell;
    }
    let which = words::total_in_short(column.total);
    let which = which.map(|which| div().text_color(look.theme.muted).child(which));
    let total = div().min_w_0().truncate().child(total.to_owned());
    cell.children(which)
        .child(total.font_weight(design::weight::MEDIUM))
}

fn row_line(
    view: &Tables,
    (at, row, n): (usize, u64, Option<usize>),
    sheet: &Sheet,
    items: &design::Items,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let cells = view.open.cells(row);
    let worked = sheet.line(&cells);
    let columns = view.open.shown();
    let is_open = view.open.is_beside(row);
    let drawn = columns.iter().enumerate().map(|(place, column)| {
        let is_here = |of: &At| (of.row, of.column, of.among) == (row, column.column, Among::Rows);
        let frame = div()
            .relative()
            .flex_none()
            .w(design::rem(width(view, column)))
            .h_full()
            .border_r_1()
            .border_color(theme.border);
        let writing = view.open.writing_in(row, column.column);
        let id = view.id_of_cell(row, column.column, Among::Rows);
        let writer = here::name(view, &writing, &id);
        let writer = writer.map(|name| match words::stands_right(column) {
            true => name.left_0(),
            false => name.right_0(),
        });
        let frame = match view.open.at.as_ref().filter(|of| is_here(of)) {
            Some(of) => frame.child(cell::written(view, of, column, look, cx)),
            None => {
                let shown = cell_shown(view, row, (place, column), &worked, look, cx);
                frame.child(items.cell(at, place, shown, Role::GridCell))
            }
        };
        frame.children(writer)
    });
    let drawn: Vec<Div> = drawn.collect();
    let number = n.map(|n| {
        let opens = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.opens_row(row, cx);
        });
        let named = view.open.named_by(row);
        let hover = theme.hover;
        div()
            .id(SharedString::from(format!("table-open-{named}")))
            .role(Role::Button)
            .aria_label(say!(open_row, row = n as u64))
            .size_full()
            .flex()
            .items_center()
            .justify_end()
            .pr(space::SM)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .hover(move |style| style.bg(hover))
            .on_click(opens)
            .child(n.to_string())
    });
    let begins = n.is_none().then(|| {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_end()
            .pr(space::SM)
            .child(design::icon("plus", ladder.icon_row).text_color(theme.muted))
    });
    let named = view.open.named_by(row);
    let hover = theme.hover;
    div()
        .id(SharedString::from(format!("table-row-{named}")))
        .role(Role::Row)
        .w_full()
        .h(LINE_H)
        .flex()
        .border_b_1()
        .border_color(theme.border)
        .relative()
        .when(is_open, |line| line.bg(theme.highlight_soft))
        .when(!is_open, |line| line.hover(move |style| style.bg(hover)))
        .child(
            div()
                .flex_none()
                .w(design::rem(NUMBER_W))
                .children(number)
                .children(begins),
        )
        .children(drawn)
        .children(is_open.then(|| open_rule(theme)))
        .into_any_element()
}

/// The rule before the row that stands open beside the others.
fn open_rule(theme: &Theme) -> Div {
    let rule = div().absolute().left_0().top_0().bottom_0();
    rule.w(design::rem(2.)).bg(theme.highlight)
}

/// A cell nobody here is writing in.
fn cell_shown(
    view: &Tables,
    row: u64,
    (place, column): (usize, &Column),
    worked: &Worked,
    look: Look,
    cx: &Context<Tables>,
) -> Stateful<Div> {
    let id = view.id_of_cell(row, column.column, Among::Rows);
    let (words, drawn) = drawn(view, row, column, worked, (look, false));
    let is_right = words::stands_right(column);
    let lit = view.open.fresh.cell(row, column.column, cx);
    let writer = fresh::writer(view, lit, look);
    let writer = writer.map(|name| match is_right {
        true => name.left(space::XS),
        false => name.right(space::XS),
    });
    let writing = view.open.writing_in(row, column.column);
    let source = cell::source(view, row, column, look, cx);
    let said = format!("{}: {words}", column.name);
    div()
        .id(SharedString::from(id))
        .aria_label(here::aloud(view, &writing, said))
        .size_full()
        .flex()
        .items_center()
        .px(space::SM)
        .when(place == 0, |cell| cell.font_weight(design::weight::MEDIUM))
        .when(is_right, |cell| cell.justify_end().figures())
        .relative()
        .children(fresh::light(lit, look.theme))
        .children(here::edge(view, &writing))
        .map(|cell| match is_right {
            true => cell.children(source).child(drawn),
            false => cell.child(drawn).children(source),
        })
        .children(writer)
}

/// What a cell says and how it is drawn: a face beside a name, a mark before a choice, a tick for yes and
/// a line for no, and words nobody could read as the column's kind on a ground of their own. A formula
/// that comes to nothing says what it lacks.
pub(super) fn drawn(
    view: &Tables,
    row: u64,
    column: &Column,
    worked: &Worked,
    (look, wraps): (Look, bool),
) -> (String, Div) {
    let Look { ladder, theme, .. } = look;
    let number = column.column;
    let line = div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.body);
    let cell = match worked.cell(number) {
        Ok(cell) => cell,
        Err(fault) => {
            let is_begun = row != view.sends.draft();
            let (said, ink) = match worked.lacks(fault) {
                Some(_) if !is_begun => (String::new(), theme.muted),
                Some(lacks) => (say!(lacks, column = lacks.name.clone()), theme.muted),
                None => (fault.code().to_owned(), theme.danger),
            };
            let words = div().min_w_0().truncate().child(said.clone());
            return (said, line.text_color(ink).child(words));
        }
    };
    let words = div().min_w_0().when(!wraps, Styled::truncate);
    let (said, drawn) = match cell.as_ref() {
        Cell::Missing(why) => {
            let why = match why.is_empty() {
                true => say!(not_found).to_owned(),
                false => why.clone(),
            };
            let drawn = line.text_color(theme.muted);
            (why.clone(), drawn.child(words.child(why)))
        }
        Cell::Person(account) => {
            let name = view.named(*account);
            let face = face(view, *account, look);
            (name.clone(), line.child(face).child(words.child(name)))
        }
        Cell::Yes(true) => {
            let tick = design::icon("check", ladder.icon_row);
            (say!(yes).to_owned(), line.child(tick))
        }
        Cell::Yes(false) => {
            let dash = design::icon("minus", ladder.icon_row).text_color(theme.muted);
            (say!(no).to_owned(), line.child(dash))
        }
        cell => {
            let is_pending = view.open.on_its_way(row, number).is_some();
            let rulebook = &view.open.rulebook;
            let is_odd = rulebook.is_unread(column, cell) & !is_pending;
            let said = said(rulebook, column, cell);
            let opens = rulebook.opened(column, cell).is_some();
            let is_a_link = matches!(cell, Cell::Link(_)) | opens;
            let drawn = words
                .when(is_odd, |words| warning(words, theme))
                .when(is_a_link, |words| words.text_color(theme.link))
                .child(said.clone());
            let dot = dots::dot(column, cell, theme);
            (said, line.children(dot).child(drawn))
        }
    };
    (said, drawn)
}

/// Never let an edge cut a total into what looks like another number. A group label moves with the
/// columns, unlike the fixed count at the foot.
fn totals(
    view: &Tables,
    columns: &[&Column],
    head: Option<&Head>,
    look: Look,
    cx: &App,
) -> Vec<Div> {
    let room = view.open.across.room(head.is_none());
    let amounts = head.map_or(&view.open.arranged.totals, |head| &head.totals);
    let cells = columns
        .iter()
        .zip(amounts)
        .zip(spans(view, columns, cx))
        .skip(1);
    cells
        .map(|((column, total), span)| {
            let words = match fits(&room, &span) {
                true => total.as_str(),
                false => "",
            };
            total_cell(view, column, words, look)
        })
        .collect()
}

/// What each column comes to over the rows shown. The room before the second is that of [`under_the_rows`].
fn foot(view: &Tables, columns: &[&Column], look: Look, cx: &App) -> impl IntoElement + use<> {
    let theme = look.theme;
    let first = columns.first().map_or(0., |column| width(view, column));
    let totals = totals(view, columns, None, look, cx);
    div()
        .id("table-foot")
        .flex_none()
        .w_full()
        .h(FOOT_H)
        .pb(BAR_H)
        .flex()
        .items_center()
        .border_t_1()
        .border_color(theme.border)
        .child(div().flex_none().w(design::rem(NUMBER_W + first)))
        .children(totals)
}

/// "128 of 5,214", or how far the rows were read.
pub(super) fn counted(view: &Tables) -> String {
    let rows = view.open.table().map_or(0, |table| table.rows);
    let found = view.open.arranged.found as u64;
    let of = design::grouped(rows);
    if !view.open.is_whole() {
        let read = design::grouped(view.open.rows.len() as u64);
        return say!(rows_read, read, of);
    }
    match found == rows {
        true => say!(rows_count, count = rows),
        false => say!(found_of, found = design::grouped(found), of),
    }
}

/// How far a file's rows are in, while they are on their way.
pub(super) fn under_way(
    view: &Tables,
    look: Look,
    cx: &Context<Tables>,
) -> Option<impl IntoElement + use<>> {
    let Look { ladder, theme, .. }: Look<'_> = look;
    let ladder: &Ladder = ladder;
    let going = view.going.as_ref()?;
    if view.route.table() != Some(going.table) {
        return None;
    }
    let landed = design::grouped(going.landed as u64);
    let of = design::grouped(going.of() as u64);
    let said = say!(rows_are_in, landed, of);
    let words = match &going.refused {
        Some(why) => format!("{said} {why}"),
        None => said,
    };
    let again = going.refused.is_some().then(|| {
        let again = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.adds_more(cx));
        design::button("table-go-on", say!(go_on), ladder, theme, again).small()
    });
    let share = going.landed as f32 / going.of().max(1) as f32;
    let bar = div()
        .w(design::rem(160.))
        .h(design::rem(4.))
        .rounded_full()
        .bg(theme.border)
        .child(
            div()
                .h_full()
                .w(view::relative(share))
                .rounded_full()
                .bg(theme.primary),
        );
    Some(
        div()
            .id("table-under-way")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label(words.clone())
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .px(space::MD)
            .py(space::SM)
            .border_t_1()
            .border_color(theme.border)
            .child(bar)
            .child(design::beside(div().child(words)).flex_1())
            .children(again),
    )
}
