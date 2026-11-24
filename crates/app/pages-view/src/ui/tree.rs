//! The pages down the side, drawn: each place's tree with a chevron on a page that holds pages,
//! the row a held page lands on edged where it lands, and the presses that hold, drag and drop.
use std::rc::Rc;

use pages::PageId;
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
    found: &[Found],
    touch: bool,
    cx: Cx,
    k: &Kit,
) -> Option<Stateful<Div>> {
    let searching = view.searching();
    let query = view.search.text().trim().to_lowercase();
    let rows: Vec<&Found> = match searching {
        true => found
            .iter()
            .filter(|row| row.title.to_lowercase().contains(&query))
            .collect(),
        false => crate::tree::shown(found, &view.unfolded),
    };
    if rows.is_empty() {
        return None;
    }
    let drawn: Rc<[PageId]> = rows.iter().map(|row| row.page).collect();
    let mut drawn_rows = Vec::new();
    for found in rows {
        drawn_rows.push(tree_row(view, found, searching, cx, k));
    }
    let land = cx.listener(|view: &mut Pages, _: &MouseUpEvent, _, cx| view.drop_row(cx));
    let list = div()
        .id(ElementId::Name(id.into()))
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

fn tree_row(view: &Pages, found: &Found, searching: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let page = found.page;
    let here = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
    let depth = match searching {
        true => 0.,
        false => found.depth as f64,
    };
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
    let folds = found.has_children & !searching;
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
        .child(div().flex_1().min_w_0().truncate().child(label))
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .aria_selected(here)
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
