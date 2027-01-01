//! Every table of the network, and the two ways to a new one: a file, or an empty table to type in.
use tables_contract::Listed;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems};

use super::{Look, page_alone};
use crate::{Route, Tables};

pub(super) fn page(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let body = tables(view, look, cx);
    if look.ladder.touch {
        let title = say!(tables).to_owned();
        return page_alone(view, (title, None), news(view, look, cx), body, look, cx);
    }
    let Look { ladder, theme, .. } = look;
    let is_whole = view.tables.as_ref().filter(|pages| !pages.goes_on());
    let count = is_whole
        .map(|pages| pages.rows().len())
        .filter(|count| *count > 0);
    let count = count.map(|count| say!(tables_count, count = count as u64));
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .h(design::rem(52.))
        .px(space::BLOCK)
        .child(
            div()
                .flex_1()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .children(count),
        )
        .children(news(view, look, cx));
    div()
        .w_full()
        .max_w(design::rem(880.))
        .h_full()
        .mx_auto()
        .flex()
        .flex_col()
        .child(head)
        .child(div().flex_1().min_h_0().child(body))
        .into_any_element()
}

/// The ways to a new table, for whoever has an account.
fn news(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if !view.may_write() {
        return Vec::new();
    }
    let opens =
        cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| view.picks_a_file(window, cx));
    let makes = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.makes_a_table(cx));
    if ladder.touch {
        let file = design::icon("upload", ladder.icon);
        let plus = design::icon("plus", ladder.icon);
        let file =
            design::icon_button("tables-file", file, say!(open_a_file), ladder, theme, opens);
        let new = design::icon_button("tables-new", plus, say!(new_table), ladder, theme, makes);
        return vec![file.into_any_element(), new.into_any_element()];
    }
    let file = design::button("tables-file", say!(from_a_file), ladder, theme, opens)
        .kind(design::Kind::Quiet)
        .small();
    let new = design::button("tables-new", say!(new_table), ladder, theme, makes)
        .kind(design::Kind::Primary)
        .enabled(!view.sends.is_out())
        .busy(view.sends.creating())
        .small();
    vec![file.into_any_element(), new.into_any_element()]
}

fn tables(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let reading = || {
        let coming = design::coming("tables-coming", say!(reading_the_tables), ladder, theme);
        coming
            .said(design::placeholder::ROWS)
            .build()
            .into_any_element()
    };
    let Some(pages) = &view.tables else {
        return reading();
    };
    if let Some(refused) = pages.failed() {
        let again = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            view.read_tables(cx);
            cx.notify();
        });
        let why = design::sentence(refused);
        return design::refused("tables", why, ladder, theme, again).into_any_element();
    }
    if pages.is_loading() {
        return reading();
    }
    let none = pages.rows().is_empty().then(|| {
        design::empty_state(
            "tables-none",
            "table",
            say!(no_tables),
            say!(no_tables_about),
            ladder,
            theme,
        )
    });
    let has_names = !look.alone & !pages.rows().is_empty();
    let names = has_names.then(|| names(look));
    let rows = pages.rows().iter().map(|table| line(view, table, look, cx));
    let rows: Vec<AnyElement> = rows.collect();
    let more = pages.goes_on().then(|| {
        let more = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(tables) = &mut view.tables {
                tables.more(cx);
            }
        });
        design::button("tables-more", say!(show_older), ladder, theme, more)
            .kind(design::Kind::Quiet)
            .busy(pages.is_reading_more())
    });
    div()
        .id("tables-list")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(space::XL)
        .children(none)
        .children(names)
        .children(rows)
        .children(more)
        .children(removed(view, look, cx))
        .into_any_element()
}

/// The tables that were removed, put away until somebody looks for one to bring back.
fn removed(
    view: &Tables,
    look: Look,
    cx: &mut Context<Tables>,
) -> Option<impl IntoElement + use<>> {
    let Look { ladder, theme, .. } = look;
    let pages = view.removed.as_ref().filter(|_| view.may_write())?;
    if pages.rows().is_empty() {
        return None;
    }
    let is_open = view.shows_removed;
    let folds = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.shows_removed = !view.shows_removed;
        cx.notify();
    });
    let folds = design::button("tables-removed", say!(removed_tables), ladder, theme, folds)
        .kind(design::Kind::Quiet)
        .folds(is_open);
    let shown = pages.rows().iter().filter(|_| is_open);
    let rows: Vec<AnyElement> = shown.map(|table| gone(view, table, look, cx)).collect();
    let more = (pages.goes_on() & is_open).then(|| {
        let more = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(tables) = &mut view.removed {
                tables.more(cx);
            }
        });
        design::button("tables-removed-more", say!(show_older), ladder, theme, more)
            .kind(design::Kind::Quiet)
            .busy(pages.is_reading_more())
    });
    let part = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_start()
        .pt(space::LG)
        .child(folds)
        .children(rows)
        .children(more);
    Some(part)
}

/// A table that was removed. Its last change is the one that removed it, since none is taken after.
fn gone(view: &Tables, table: &Listed, look: Look, cx: &Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let (number, removal) = (table.table, table.change);
    let back = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
        view.take_back(number, vec![removal], false, cx);
    });
    let id = SharedString::from(format!("tables-back-{number}"));
    let back = design::button(id, say!(bring_it_back), ladder, theme, back)
        .named(say!(bring_back, name = table.name.clone()))
        .enabled(!view.sends.is_out())
        .busy(view.sends.restoring(number, removal))
        .small();
    let (who, at) = (view.named(table.changed_by), table.changed);
    let when = cx
        .timed(move |now| design::moment(at, now))
        .unwrap_or_default();
    let rows = table.rows;
    let caption = say!(rows_and_who_removed_it, rows, who, when);
    let words = design::row_words(design::row_title(table.name.clone(), ladder, theme))
        .child(design::row_caption(caption, ladder, theme));
    let row = design::row(
        SharedString::from(format!("removed-{number}")),
        ladder,
        theme,
    );
    row.flex_none()
        .w_full()
        .min_h(ladder.row_tall)
        .child(design::icon("table", ladder.icon_row).text_color(theme.muted))
        .child(words)
        .child(back)
        .into_any_element()
}

/// How wide what is said of a table beside its name is: its rows, who changed it last, and when.
const ROWS_W: Rems = design::rem(80.);
const WHO_W: Rems = design::rem(180.);
const WHEN_W: Rems = design::rem(132.);

/// The four things that are said of a table, under each other from one to the next.
fn columns(name: Div, rows: Div, who: Div, when: Div) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(space::XL)
        .child(name.flex_1().min_w_0())
        .child(rows.flex_none().w(ROWS_W).text_right().figures())
        .child(who.flex_none().w(WHO_W).min_w_0())
        .child(when.flex_none().w(WHEN_W).min_w_0())
}

fn names(look: Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let name = |words: &'static str| div().truncate().child(words);
    let names = columns(
        name(say!(table)),
        name(say!(rows)),
        name(say!(last_edit)),
        name(say!(edited_when)),
    );
    names
        .flex_none()
        .h(design::rem(32.))
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .font_weight(design::weight::MEDIUM)
        .text_color(theme.muted)
}

fn line(view: &Tables, table: &Listed, look: Look, cx: &Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let number = table.table;
    let opens = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
        view.go(Route::Table(number), cx);
    });
    let (who, at) = (view.named(table.changed_by), table.changed);
    let when = cx
        .timed(move |now| design::moment(at, now))
        .unwrap_or_default();
    let rows = table.rows;
    let aloud = say!(
        rows_and_who_changed_it,
        rows,
        who = who.clone(),
        when = when.clone()
    );
    let row = design::row(SharedString::from(format!("table-{number}")), ladder, theme);
    let row = design::pressed(row, ladder)
        .flex_none()
        .role(Role::Button)
        .aria_label(format!("{}, {aloud}", table.name))
        .focusable()
        .on_click(opens);
    if look.alone {
        let title = design::row_title(table.name.clone(), ladder, theme);
        let caption = say!(rows_and_when, rows, when);
        let words = design::row_words(title.font_weight(design::weight::MEDIUM))
            .child(design::row_caption(caption, ladder, theme));
        return row.min_h(ladder.row_tall).child(words).into_any_element();
    }
    let words = |said: String| div().truncate().text_type(ladder.body).child(said);
    let name = words(table.name.clone()).font_weight(design::weight::MEDIUM);
    let who = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .child(super::grid::face(view, table.changed_by, look))
        .child(words(who).min_w_0());
    let when = words(when).text_color(theme.muted);
    row.min_h(design::rem(44.))
        .child(columns(name, words(design::grouped(rows)), who, when))
        .into_any_element()
}
