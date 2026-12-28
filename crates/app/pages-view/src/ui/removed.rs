//! What became of the page deleted or brought back last, in a line over the pages, and the deleted
//! pages at the end of the list.
use pages_contract::RemovedPage;
use view::Div;
use view::design::{self, space};
use view::prelude::*;

use crate::removed::{Became, Told};
use crate::{Cx, Kit, Pages, words};

pub(crate) fn line(view: &Pages, cx: Cx, k: &Kit) -> Option<Div> {
    let told = view.removed.told.as_ref()?;
    let words = told.said();
    let said = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(div().flex_1().min_w_0().child(words.clone()))
        .child(div().flex_none().child(what_next(view, told, cx, k)));
    let line = div()
        .px(space::BLOCK)
        .py(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .bg(k.theme.surface);
    let goes = cx.listener(|view: &mut Pages, _: &(), _, cx| view.dismiss_told(cx));
    let (ladder, theme) = (&k.ladder, &k.theme);
    let id = "pages-became";
    Some(design::goes_line(
        id, words, said, line, ladder, theme, goes,
    ))
}

fn what_next(view: &Pages, told: &Told, cx: Cx, k: &Kit) -> AnyElement {
    let (ladder, theme) = (&k.ladder, &k.theme);
    match told.became {
        Became::Deleted => {
            let undo = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.undo_delete(cx));
            design::button("pages-undo-delete", words::UNDO_DELETE, ladder, theme, undo)
                .kind(design::Kind::Outline)
                .small()
                .busy(view.removed.is_returning(told.page))
                .into_any_element()
        }
        Became::BroughtBack => {
            let open = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.open_told(cx));
            design::button("pages-open-told", words::OPEN, ladder, theme, open)
                .kind(design::Kind::Outline)
                .small()
                .named(words::opens(&told.title))
                .into_any_element()
        }
    }
}

pub(crate) fn section(view: &Pages, cx: Cx, k: &Kit) -> Option<Div> {
    let list = view.removed.list.as_ref()?;
    if list.rows().is_empty() & list.failed().is_none() {
        return None;
    }
    let (ladder, theme) = (&k.ladder, &k.theme);
    let is_unfolded = view.removed.is_unfolded;
    let fold = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.fold_removed(cx));
    let hovered = k.theme;
    let head = design::section_head("pages-deleted", words::DELETED_PAGES, ladder, theme)
        .min_h(ladder.row)
        .role(Role::Button)
        .focusable()
        .aria_expanded(is_unfolded)
        .hover(move |style| style.bg(hovered.surface))
        .on_click(fold)
        .child(design::fold_mark(is_unfolded, ladder.icon_row));
    let head = design::pressed_row(head, ladder);
    let rows = is_unfolded.then(|| rows(view, cx, k));
    Some(div().flex().flex_col().child(head).children(rows))
}

fn rows(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let (ladder, theme) = (&k.ladder, &k.theme);
    let Some(list) = &view.removed.list else {
        return div().into_any_element();
    };
    let reads_on = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.more_removed(cx));
    if let Some(refusal) = list.failed() {
        let said = design::sentence(refusal);
        let refused = design::refused("pages-deleted-rows", said, ladder, theme, reads_on);
        return div().px(space::BLOCK).child(refused).into_any_element();
    }
    let rows: Vec<Div> = (list.rows().iter())
        .map(|removed| row(view, removed, cx, k))
        .collect();
    let names = ("pages-deleted-more", says!("deleted pages", "지운 페이지"));
    let more = design::show_more(list.further(), names, ladder, theme, reads_on);
    div()
        .flex()
        .flex_col()
        .children(rows)
        .children(more)
        .into_any_element()
}

fn row(view: &Pages, removed: &RemovedPage, cx: Cx, k: &Kit) -> Div {
    let (ladder, theme) = (&k.ladder, &k.theme);
    let page = removed.page;
    let title = words::shown_title(&removed.title);
    let called = title.clone();
    let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.bring_back(page, called.clone(), false, cx);
    });
    let id = ElementId::Name(format!("pages-bring-back-{page}").into());
    let brings_back = design::button(id, words::BRING_BACK, ladder, theme, press)
        .kind(design::Kind::Outline)
        .small()
        .busy(view.removed.is_returning(page))
        .named(words::brings_back(&title));
    let when = removed.time.map(|time| {
        design::one_line(div(), ladder)
            .text_color(theme.muted)
            .text_size(design::text::CAPTION)
            .child(words::deleted_at(time))
    });
    div()
        .min_h(ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::BLOCK)
        .child(design::icon("file-text", ladder.icon_row).text_color(theme.muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(design::one_line(div(), ladder).child(title))
                .children(when),
        )
        .child(div().flex_none().child(brings_back))
}
