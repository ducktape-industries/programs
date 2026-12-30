//! A file that was read, before any of it is added: what it is called here, which of its sheets, and each
//! column with what it is read as.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::{Look, page_alone};
use crate::file::{Coming, Reads, sample};
use crate::form::KindIs;
use crate::offers::Menu;
use crate::{Tables, words};

const COLUMN_W: Rems = design::rem(880.);

pub(super) fn page(
    view: &Tables,
    coming: &Coming,
    look: Look,
    cx: &mut Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let name = Input::new("file-name", &coming.name, say!(table_name));
    let name = design::field(name, ladder, theme).label(say!(table_name));
    let rows = coming.count() as u64;
    let columns = coming.columns.len() as u64;
    let sheet = coming.sheets.get(coming.sheet);
    let sheet = sheet.map(|sheet| sheet.name.clone()).unwrap_or_default();
    let has_sheets = coming.sheets.len() > 1;
    let has = match has_sheets {
        true => say!(rows_and_columns_on_sheet, rows, columns, sheet),
        false => say!(rows_and_columns, rows, columns),
    };
    let names = coming.names_in().map(|(row, over)| {
        let takes = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.takes_names(cx));
        let words = say!(names_in_row, row);
        let names = design::checkbox(
            "file-names",
            words,
            coming.is_named,
            true,
            ladder,
            theme,
            takes,
        );
        let are_left = coming.is_named & (over > 0);
        let left = are_left.then(|| design::quiet(say!(rows_over_the_names, rows = over), theme));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .child(names)
            .children(left)
    });
    let others = has_sheets.then(|| {
        let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(Menu::Sheets, click, window, cx);
        });
        design::button("file-sheets", say!(another_sheet), ladder, theme, opens)
            .small()
            .drops(false)
    });
    let has = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(design::beside(div().child(has)))
        .children(others);
    let reads = coming.columns.iter().enumerate();
    let reads: Vec<_> = reads
        .map(|(at, of)| reads_as(at, of, view.today, look, cx))
        .collect();
    let odd = coming.columns.iter().filter(|of| of.unread > 0);
    let odd = odd.map(|of| {
        let said = words::unread(&of.kind, &of.name, of.unread as u64, &of.like);
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .p(space::SM)
            .rounded(design::rem(6.))
            .bg(theme.warning_soft)
            .child(design::icon("triangle-alert", ladder.icon_row))
            .child(design::beside(div().child(said)).flex_1())
    });
    let odd: Vec<Div> = odd.collect();
    let cancel = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.step_back(cx));
    let cancel = design::button("file-cancel", say!(cancel), ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    let add = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.adds_the_file(cx));
    let add = design::button("file-add", say!(add_rows, rows), ladder, theme, add)
        .kind(design::Kind::Primary)
        .busy(coming.is_out)
        .enabled(!coming.columns.is_empty());
    let read = div()
        .id("file-columns")
        .role(Role::Table)
        .aria_label(say!(columns))
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme.border)
        .children(reads);
    let column = div()
        .w_full()
        .max_w(COLUMN_W)
        .mx_auto()
        .px(space::LG)
        .py(space::MD)
        .flex()
        .flex_col()
        .gap(space::MD)
        .child(name)
        .child(has)
        .children(names)
        .child(read)
        .children(odd)
        .child(design::quiet(say!(who_reads_it), theme))
        .child(design::form_verbs(cancel, add));
    let body = div()
        .id("file-body")
        .size_full()
        .overflow_y_scroll()
        .child(column);
    let title = coming.file.clone();
    if look.alone {
        return page_alone(
            view,
            (title, None),
            Vec::new(),
            body.into_any_element(),
            look,
            cx,
        );
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .h(ladder.header)
                .w_full()
                .max_w(COLUMN_W)
                .mx_auto()
                .px(space::LG)
                .child(design::heading("file-title", title, 1, theme)),
        )
        .child(div().flex_1().min_h_0().child(body))
        .into_any_element()
}

/// One column of the file: what it is called, what it is read as, and what is in it.
fn reads_as(at: usize, of: &Reads, today: i32, look: Look, cx: &Context<Tables>) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let kind = KindIs::of(&of.kind);
    let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
        view.opens_menu(Menu::ReadAs(at), click, window, cx);
    });
    let id = SharedString::from(format!("file-column-{at}"));
    let named = say!(
        column_is_read_as,
        column = of.name.clone(),
        kind = words::kind(kind).to_owned()
    );
    let kind = design::button(id, words::kind(kind), ladder, theme, opens)
        .small()
        .named(named)
        .drops(false);
    let samples = of.samples.iter().map(|typed| sample(of, typed, today));
    let samples: Vec<String> = samples.collect();
    let held = div()
        .min_w_0()
        .truncate()
        .text_color(theme.muted)
        .child(samples.join(", "));
    let note = div()
        .min_w_0()
        .truncate()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(words::note(&of.note));
    let name = div()
        .min_w_0()
        .truncate()
        .text_type(ladder.label)
        .child(of.name.clone());
    let row = div()
        .id(SharedString::from(format!("file-reads-{at}")))
        .role(Role::Row)
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .py(space::XS)
        .border_b_1()
        .border_color(theme.border);
    match look.alone {
        true => row
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(name)
                    .child(held),
            )
            .child(kind),
        false => row
            .child(name.flex_none().w(design::rem(150.)))
            .child(div().flex_none().w(design::rem(130.)).child(kind))
            .child(held.flex_1())
            .child(note.flex_none().w(design::rem(190.))),
    }
}
