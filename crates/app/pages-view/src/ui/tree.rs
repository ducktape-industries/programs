//! The pages down the side, drawn: each place's tree with a chevron on a page that holds pages,
//! the row a held page lands on edged where it lands, the presses that hold, drag and drop, and
//! while the field searches, each place's hits with the words found marked.
use std::rc::Rc;

use pages_contract::{Hit, PageId};
use view::HighlightStyle;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::store::Found;
use crate::tree::Spot;
use crate::{Cx, Kit, Pages, words};

const SMALLEST_PRESS: Pixels = px(24.);

pub(crate) fn list(
    view: &Pages,
    id: String,
    named: &'static str,
    found: &[Found],
    touch: bool,
    cx: Cx,
    k: &Kit,
) -> Option<Stateful<Div>> {
    let rows: Vec<&Found> = crate::tree::shown(found, &view.unfolded);
    if rows.is_empty() {
        return None;
    }
    let drawn: Rc<[PageId]> = rows.iter().map(|row| row.page).collect();
    let mut drawn_rows = Vec::new();
    for found in rows {
        drawn_rows.push(tree_row(view, found, cx, k));
    }
    let land = cx.listener(|view: &mut Pages, _: &MouseUpEvent, _, cx| view.drop_row(cx));
    let list = div()
        .id(ElementId::Name(id.into()))
        .role(Role::Tree)
        .aria_label(named)
        .flex()
        .flex_col()
        .children(drawn_rows)
        .on_mouse_up(MouseButton::Left, land);
    Some(match touch {
        true => lifted_by_a_long_press(list, drawn, cx),
        false => held_by_a_press(list, drawn, cx),
    })
}

fn held_by_a_press(list: Stateful<Div>, drawn: Rc<[PageId]>, cx: Cx) -> Stateful<Div> {
    let (held, over) = (drawn.clone(), drawn);
    let hold = cx.listener(move |view: &mut Pages, event: &MouseDownEvent, _, _| {
        view.hold_row(event.position, &held)
    });
    let drag = cx.listener(move |view: &mut Pages, event: &MouseMoveEvent, _, cx| {
        match event.pressed_button {
            Some(MouseButton::Left) => view.drag_row(event.position, &over, cx),
            _ => view.put_down(cx),
        }
    });
    list.on_mouse_down(MouseButton::Left, hold)
        .on_mouse_move(drag)
}

fn lifted_by_a_long_press(list: Stateful<Div>, drawn: Rc<[PageId]>, cx: Cx) -> Stateful<Div> {
    let (held, over) = (drawn.clone(), drawn);
    let lift = cx.listener(move |view: &mut Pages, event: &ClickEvent, _, cx| {
        view.hold_row(event.position(), &held);
        cx.notify();
    });
    let drag = cx.listener(move |view: &mut Pages, event: &MouseMoveEvent, _, cx| {
        view.drag_row(event.position, &over, cx)
    });
    list.on_aux_click(lift).on_mouse_move(drag)
}

pub(crate) fn hits(view: &Pages, id: String, mine: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let hits = view.hits.of(mine);
    let quiet = |said: String| {
        div()
            .px(space::BLOCK)
            .text_color(theme.muted)
            .text_size(design::text::SECONDARY)
            .child(said)
            .into_any_element()
    };
    let found = match &hits.found {
        Loadable::Failed(refusal) => return quiet(refusal.to_string()),
        loadable => loadable.ready(),
    };
    let Some(found) = found else {
        return div().into_any_element();
    };
    if found.is_empty() {
        return quiet(words::NO_PAGES_MATCH.to_owned());
    }
    let terms = ::words::search_terms(&view.hits.asked);
    let rows: Vec<AnyElement> = (found.iter())
        .map(|hit| hit_row(view, hit, &terms, cx, k))
        .collect();
    let more = hits.more.is_some().then(|| {
        let reads_on =
            cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.more_hits(mine, cx));
        div()
            .id(ElementId::Name(format!("{id}-more").into()))
            .min_h(k.ladder.row)
            .flex()
            .items_center()
            .px(space::BLOCK)
            .text_color(theme.muted)
            .text_size(design::text::SECONDARY)
            .child(words::MORE_FOUND)
            .role(Role::Button)
            .focusable()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface))
            .on_click(reads_on)
    });
    div()
        .id(ElementId::Name(id.into()))
        .flex()
        .flex_col()
        .children(rows)
        .children(more)
        .into_any_element()
}

fn hit_row(view: &Pages, hit: &Hit, terms: &[String], cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let page = hit.page.id;
    let block = hit.block.as_ref().map(|block| block.id);
    let here = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
    let mark = HighlightStyle {
        background_color: Some(theme.warning_soft),
        ..HighlightStyle::default()
    };
    let said = hit.block.as_ref().map(|block| {
        let (line, found) = crate::search::excerpt(&block.text, terms);
        let marks: Vec<_> = found.into_iter().map(|range| (range, mark)).collect();
        div()
            .truncate()
            .text_color(theme.muted)
            .text_size(design::text::CAPTION)
            .child(StyledText::new(line).with_highlights(marks))
    });
    let title = div().truncate().child(words::shown_title(&hit.title));
    let opens =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open_hit(page, block, cx));
    div()
        .id(ElementId::Name(format!("pages-hit-{page}").into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::BLOCK)
        .when(here, |row| row.bg(theme.accent_soft))
        .child(design::icon("file-text", k.ladder.icon_row).text_color(theme.muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(title)
                .children(said),
        )
        .role(Role::Button)
        .focusable()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .on_click(opens)
        .into_any_element()
}

fn tree_row(view: &Pages, found: &Found, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let page = found.page;
    let here = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
    let depth = found.depth as f64;
    let label = match found.title.is_empty() {
        true => words::UNTITLED.to_owned(),
        false => found.title.clone(),
    };
    let slot = div()
        .flex_none()
        .min_w(SMALLEST_PRESS)
        .min_h(SMALLEST_PRESS)
        .flex()
        .items_center()
        .justify_center();
    let folds = found.has_children;
    let fold = match folds {
        true => {
            let open = view.unfolded.contains(&page);
            let chevron = match open {
                true => "chevron-down",
                false => "chevron-right",
            };
            let toggle =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.fold(page, cx));
            slot.id(ElementId::Name(format!("pages-tree-fold-{page}").into()))
                .child(design::icon(chevron, k.ladder.icon_row).text_color(theme.muted))
                .role(Role::Button)
                .focusable()
                .aria_label(words::pages_under(&label))
                .aria_expanded(open)
                .cursor_pointer()
                .on_click(toggle)
                .consumes_click()
                .into_any_element()
        }
        false => slot.into_any_element(),
    };
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open(page, cx));
    let row = div()
        .id(ElementId::Name(format!("pages-tree-{page}").into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .pl(design::rem(4. + 16. * depth))
        .pr(space::BLOCK)
        .when(here, |row| row.bg(theme.accent_soft))
        .child(fold)
        .child(design::icon("file-text", k.ladder.icon_row).text_color(theme.muted))
        .child(div().flex_1().min_w_0().truncate().child(label.clone()))
        .role(Role::TreeItem)
        .aria_label(label)
        .aria_level(found.depth + 1)
        .aria_selected(here)
        .focusable()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .on_click(opens);
    let row = match view.landing(page) {
        Some(spot) => lands(row, spot, &theme),
        None => row,
    };
    placed(row, page, cx).into_any_element()
}

fn lands(row: Stateful<Div>, spot: Spot, theme: &Theme) -> Stateful<Div> {
    let row = match spot {
        Spot::Before => row.border_t_2(),
        Spot::Inside => row.border_2(),
        Spot::After => row.border_b_2(),
    };
    row.border_color(theme.accent)
}

fn placed(row: Stateful<Div>, page: PageId, cx: Cx) -> Stateful<Div> {
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, _| {
        view.drawn_row(page, *bounds)
    });
    row.relative().child(
        sensor(format!("pages-tree-bounds-{page}"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard),
    )
}
