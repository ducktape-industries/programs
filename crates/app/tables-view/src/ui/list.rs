//! Every table of the network, and the two ways to a new one: a file, or an empty table to type in.
use tables_contract::Listed;
use view::design::{self, space};
use view::prelude::*;

use super::{Look, page_alone};
use crate::{Route, Tables};

pub(super) fn page(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let body = tables(view, look, cx);
    if look.alone {
        let title = say!(tables).to_owned();
        return page_alone(view, (title, None), news(view, look, cx), body, look, cx);
    }
    let Look { ladder, theme, .. } = look;
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .h(ladder.header)
        .child(design::heading("tables-title", say!(tables), 1, theme).flex_1())
        .children(news(view, look, cx));
    let column = div()
        .w_full()
        .max_w(design::rem(880.))
        .h_full()
        .mx_auto()
        .px(space::LG)
        .pt(space::MD)
        .flex()
        .flex_col()
        .child(head)
        .child(div().flex_1().min_h_0().child(body));
    column.into_any_element()
}

/// The ways to a new table, for whoever has an account.
fn news(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if !view.may_write() {
        return Vec::new();
    }
    let opens = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.picks_a_file(cx));
    let makes = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.makes_a_table(cx));
    if look.alone {
        let file = design::icon("upload", ladder.icon);
        let plus = design::icon("plus", ladder.icon);
        let file =
            design::icon_button("tables-file", file, say!(open_a_file), ladder, theme, opens);
        let new = design::icon_button("tables-new", plus, say!(new_table), ladder, theme, makes);
        return vec![file.into_any_element(), new.into_any_element()];
    }
    let new = design::button("tables-new", say!(new_table), ladder, theme, makes)
        .busy(view.sends.is_out());
    let file = design::button("tables-file", say!(open_a_file), ladder, theme, opens)
        .kind(design::Kind::Primary);
    vec![new.into_any_element(), file.into_any_element()]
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
        view.take_back(number, vec![removal], cx);
    });
    let id = SharedString::from(format!("tables-back-{number}"));
    let back = design::button(id, say!(take_it_back), ladder, theme, back)
        .named(say!(bring_back, name = table.name.clone()))
        .busy(view.sends.is_out())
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
    let caption = say!(rows_and_who_changed_it, rows, who, when);
    let words = design::row_words(design::row_title(table.name.clone(), ladder, theme))
        .child(design::row_caption(caption, ladder, theme));
    let row = design::row(SharedString::from(format!("table-{number}")), ladder, theme);
    design::pressed(row, ladder)
        .flex_none()
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(table.name.clone())
        .focusable()
        .on_click(opens)
        .child(design::icon("table", ladder.icon_row).text_color(theme.muted))
        .child(words)
        .into_any_element()
}
