//! A file that was read, before any of it is added: what it is called here, which of its sheets, and each
//! column with what it is read as.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful, relative};

use super::over::dropping;
use super::{Look, against, page_alone};
use crate::against::LISTED;
use crate::file::{Coming, Reads, sample};
use crate::form::KindIs;
use crate::offers::Menu;
use crate::{Tables, words};

const COLUMN_W: Rems = design::rem(880.);
const KIND_W: Rems = design::rem(120.);
/// Where the picture of a call may lie beside the last warning on a phone.
const CLEAR_AT_RIGHT: Rems = design::rem(80.);

pub(super) fn page(
    view: &Tables,
    coming: &Coming,
    look: Look,
    cx: &mut Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let cancel = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.step_back(cx));
    let cancel = design::button("file-cancel", say!(cancel), ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    let names = names(coming, look, cx);
    let mut column: Vec<AnyElement> = Vec::new();
    let goes = against::where_it_goes(view, coming, look, cx);
    column.extend(goes.map(IntoElement::into_any_element));
    if let Some(against) = coming.for_the_table() {
        let to_take = against.met.to_take() as u64;
        let takes = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            view.takes_what_the_file_says(cx);
        });
        let words = match against.is_worked_out() & (to_take == 0) {
            true => say!(nothing_to_take).to_owned(),
            false => say!(take_the_changes, rows = to_take),
        };
        let takes = design::button("file-take", words, ladder, theme, takes)
            .kind(design::Kind::Primary)
            .enabled(to_take > 0);
        let holds = holds(view, coming, look, cx);
        column.push(div().flex().child(holds).into_any_element());
        column.extend(names.map(IntoElement::into_any_element));
        column.extend(against::what_it_says(view, against, look, cx));
        let foot = design::form_verbs(cancel, takes);
        return framed(view, column, None, foot, look, cx);
    }
    let field = Input::new("file-name", &coming.name, say!(table_name));
    let field = design::field(field, ladder, theme);
    let label = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(div().flex_1().child(say!(table_name)))
        .child(holds(view, coming, look, cx));
    let name = div().flex().flex_col().gap(space::XXS);
    let name = name.child(label).child(field);
    column.push(name.into_any_element());
    column.extend(names.map(IntoElement::into_any_element));
    let reads = coming.columns.iter().enumerate();
    let reads = reads.map(|(at, of)| reads_as(view, at, of, look, cx));
    let reads: Vec<_> = reads.collect();
    let reads = div()
        .id("file-columns")
        .role(Role::Table)
        .aria_label(say!(columns))
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme.border)
        .children(reads);
    column.push(reads.into_any_element());
    let odd = coming.columns.iter().enumerate();
    let odd = odd
        .filter_map(|(at, of)| does_not_fit(coming, at, of, look, cx))
        .collect();

    let add = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.adds_the_file(cx));
    let rows = coming.count() as u64;
    let add = design::button("file-add", say!(add_rows, rows), ladder, theme, add)
        .kind(design::Kind::Primary)
        .busy(coming.is_out)
        .enabled(!coming.columns.is_empty());
    let foot = design::form_verbs(cancel, add);
    framed(view, column, Some(odd), foot, look, cx)
}

/// How much is in the file, and the way to another of its sheets.
fn holds(view: &Tables, coming: &Coming, look: Look, cx: &Context<Tables>) -> Div {
    let Look { ladder, theme, .. } = look;
    let rows = coming.count() as u64;
    let columns = coming.columns.len() as u64;
    let sheet = coming.sheets.get(coming.sheet);
    let sheet = sheet.map(|sheet| sheet.name.clone()).unwrap_or_default();
    let others = (coming.sheets.len() > 1).then(|| {
        let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(Menu::Sheets, click, window, cx);
        });
        let button = design::button("file-sheets", sheet, ladder, theme, opens)
            .kind(design::Kind::Quiet)
            .small()
            .named(say!(another_sheet))
            .drops(view.has_open(Menu::Sheets));
        dropping(view, Menu::Sheets, button, cx)
    });
    div()
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(say!(rows_and_columns, rows, columns))
        .children(others)
}

/// Whether its first row names the columns, where one may.
fn names(coming: &Coming, look: Look, cx: &Context<Tables>) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let (row, over) = coming.names_in()?;
    let takes = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.takes_names(cx));
    let words = match row {
        1 => say!(first_row_names).to_owned(),
        row => say!(names_in_row, row),
    };
    let is_named = coming.is_named;
    let names = design::checkbox("file-names", words, is_named, true, ladder, theme, takes);
    let are_left = is_named & (over > 0);
    let left = are_left.then(|| design::quiet(say!(rows_over_the_names, rows = over), theme));
    let names = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(names);
    Some(names.children(left))
}

/// The cells of a column that hold what its kind can't take, each on asking.
fn does_not_fit(
    coming: &Coming,
    at: usize,
    of: &Reads,
    look: Look,
    cx: &Context<Tables>,
) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let first = of.odd.first()?;
    let said = say!(
        stay_as_text,
        column = of.name.clone(),
        count = of.odd.len() as u64,
        like = first.typed.clone()
    );
    let is_unfolded = coming.unfolded == Some(at);
    let toggles = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
        view.unfolds_what_does_not_fit(at, cx);
    });
    let id = SharedString::from(format!("file-odd-{at}"));
    let action = match is_unfolded {
        true => say!(fold_them).to_owned(),
        false => say!(see_cells, count = of.odd.len() as u64),
    };
    let cells = is_unfolded.then(|| {
        let cells = of.odd.iter().take(LISTED).enumerate();
        let cells = cells.map(|(n, cell)| {
            let row = say!(row_number, row = u64::from(cell.row));
            div()
                .id(SharedString::from(format!("file-odd-{at}-{n}")))
                .role(Role::ListItem)
                .aria_label(format!("{row}, {}", cell.typed))
                .flex()
                .flex_wrap()
                .gap_x(space::MD)
                .child(div().text_color(theme.muted).child(row))
                .child(cell.typed.clone())
        });
        against::list("file-odd", cells.collect(), of.odd.len(), look)
    });
    let name = format!("{said}: {action}");
    let action = div()
        .text_type(ladder.label)
        .text_color(theme.highlight)
        .child(action);
    let words = div().flex_1().min_w_0().flex().flex_col().gap(space::XS);
    let hover = theme.hover;
    let head = div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .aria_expanded(is_unfolded)
        .focusable()
        .min_h(ladder.hit)
        .flex()
        .items_start()
        .gap(space::SM)
        .py(space::XS)
        .hover(move |style| style.bg(hover))
        .on_click(toggles)
        .child(design::icon("triangle-alert", ladder.icon_row).text_color(theme.warning))
        .child(words.child(said).child(action));
    let all = div().flex_none().flex().flex_col();
    Some(all.child(design::pressed_row(head, ladder)).children(cells))
}

/// The page around what is said of the file: the columns, what is said before it is added, and the way to
/// do that, which on a phone stay in sight at the foot.
fn framed(
    view: &Tables,
    column: Vec<AnyElement>,
    warnings: Option<Vec<Div>>,
    verbs: Div,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let stack = || {
        let stack = div().w_full().max_w(COLUMN_W).mx_auto();
        stack.px(space::BLOCK).flex().flex_col()
    };
    let column = stack().gap(space::LG).py(space::MD).children(column);
    let body = div().id("file-body").overflow_y_scroll();
    let title = say!(import_file);
    let privacy = warnings
        .as_ref()
        .map(|_| design::quiet(say!(who_reads_it), theme));
    let warnings = warnings.unwrap_or_default();
    if look.alone {
        let warnings = (!warnings.is_empty()).then(|| {
            let list = stack().gap(space::SM).pr(CLEAR_AT_RIGHT).children(warnings);
            div()
                .id("file-warnings")
                .flex_none()
                .max_h(relative(1. / 3.))
                .overflow_y_scroll()
                .border_t_1()
                .border_color(theme.border)
                .child(list)
        });
        let foot = stack()
            .gap(space::SM)
            .flex_none()
            .py(space::SM)
            .border_t_1()
            .border_color(theme.border)
            .children(privacy)
            .child(verbs);
        let page = div()
            .size_full()
            .flex()
            .flex_col()
            .child(body.flex_1().min_h_0().child(column))
            .children(warnings)
            .child(foot);
        let title = (title.to_owned(), None);
        return page_alone(view, title, Vec::new(), page.into_any_element(), look, cx);
    }
    let title = design::heading("file-title", title, 1, theme);
    let head = stack().flex_none().h(ladder.header).justify_center();
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(head.child(title))
        .child(
            body.flex_1()
                .min_h_0()
                .child(column.children(warnings).children(privacy).child(verbs)),
        )
        .into_any_element()
}

/// One column of the file: what it is called, what is in it and what it is read as.
fn reads_as(
    view: &Tables,
    at: usize,
    of: &Reads,
    look: Look,
    cx: &Context<Tables>,
) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let kind = KindIs::of(&of.kind);
    let menu = Menu::ReadAs(at);
    let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
        view.opens_menu(menu, click, window, cx);
    });
    let id = SharedString::from(format!("file-column-{at}"));
    let named = say!(
        column_is_read_as,
        column = of.name.clone(),
        kind = words::kind(kind).to_owned()
    );
    let (hover, is_open) = (theme.hover, view.has_open(menu));
    let mark = design::drop_mark(is_open, ladder.icon_row).text_color(theme.muted);
    let kind = div()
        .id(id)
        .role(Role::Button)
        .aria_label(named)
        .aria_has_popup(view::accesskit::HasPopup::Menu)
        .aria_expanded(is_open)
        .focusable()
        .w(KIND_W)
        .h(ladder.hit)
        .px(space::XS)
        .flex()
        .items_center()
        .justify_between()
        .hover(move |style| style.bg(hover))
        .on_click(opens)
        .child(words::kind(kind))
        .child(mark);
    let kind = dropping(view, menu, design::pressed(kind, ladder), cx);
    let fails = !of.odd.is_empty();
    let fails = fails.then(|| {
        let mark = design::icon("triangle-alert", ladder.icon_row);
        mark.text_color(theme.warning)
    });
    let kind = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .children(fails)
        .child(kind);
    let samples = of.samples.iter().map(|typed| sample(of, typed, view.today));
    let samples: Vec<String> = samples.collect();
    let quiet = |said: String| {
        let words = div().min_w_0().truncate().child(said);
        words.text_type(ladder.secondary).text_color(theme.muted)
    };
    let held = quiet(samples.join(", "));
    let name = div()
        .min_w_0()
        .truncate()
        .text_type(ladder.body)
        .font_weight(design::weight::MEDIUM)
        .child(of.name.clone());
    let row = div()
        .id(SharedString::from(format!("file-reads-{at}")))
        .role(Role::Row)
        .flex_none()
        .flex()
        .items_center()
        .gap(space::BLOCK)
        .border_b_1()
        .border_color(theme.border);
    match look.alone {
        true => {
            let words = div().flex_1().min_w_0().flex().flex_col();
            row.h(design::rem(52.))
                .child(words.child(name).child(held))
                .child(kind)
        }
        false => row
            .h(design::rem(44.))
            .child(name.flex_none().w(design::rem(200.)))
            .child(held.flex_1())
            .child(
                quiet(words::note(&of.note))
                    .flex_none()
                    .w(design::rem(190.)),
            )
            .child(kind.w(design::rem(144.))),
    }
}
