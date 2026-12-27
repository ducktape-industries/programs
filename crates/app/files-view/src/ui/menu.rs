//! The menu at the pointer, over the page (`design::menu`): what a right
//! press on a row or on a folder's empty room offers (`crate::menu`), each
//! item a press, ↑ ↓ and Enter from the keys, Escape or a press outside to
//! close. A row opens it from the keys too, and says where it is while the
//! menu waits to open under it. Reads the open menu; writes the menu and
//! what its items run.
use view::accesskit::Action;

use super::*;
use crate::actions::link;
use crate::menu::{Item, MENU, Menu, On};
use crate::state::Sheet;
use crate::write::Write;

pub(super) fn over(view: &Files, screen: impl IntoElement, cx: Cx, k: &Kit) -> AnyElement {
    let menu = match view.sheet_shown() {
        Some(Sheet::Menu(menu)) => popup(view, menu, cx, k),
        _ => None,
    };
    let close = cx.listener(|view: &mut Files, _: &(), window, cx| view.close_menu(window, cx));
    modal_overlay("files-menu-overlay", words::ACTIONS, screen, menu)
        .on_dismiss(close)
        .into_any_element()
}

fn popup(view: &Files, menu: &Menu, cx: Cx, k: &Kit) -> Option<design::Menu> {
    let at = menu.at?;
    let popup = design::menu(MENU, words::ACTIONS, at, &k.theme)
        .active(menu.active)
        .on_move(
            cx.processor(|view: &mut Files, index: usize, _, cx| view.move_in_menu(index, cx)),
        );
    Some(
        view.items(&menu.on)
            .into_iter()
            .fold(popup, |popup, item| popup.item(menu_item(item, cx, k))),
    )
}

fn menu_item(item: Item, cx: Cx, k: &Kit) -> design::MenuItem {
    let id = format!("files/menu/{}", item.slug());
    let (label, glyph) = (item.label(), item.glyph());
    let removes = matches!(item, Item::Write(Write::Remove { .. }));
    let run = cx.listener(move |view: &mut Files, _: &ClickEvent, window, cx| {
        view.run(item.clone(), window, cx)
    });
    design::menu_item(id, label, &k.ladder, &k.theme, run)
        .icon(glyph)
        .when(removes, |item| item.danger())
}

pub(super) fn pointed(element: Stateful<Div>, on: On, cx: Cx) -> Stateful<Div> {
    let open = cx.listener(
        move |view: &mut Files, event: &MouseDownEvent, window, cx| {
            view.open_menu(on.clone(), Some(event.position), window, cx)
        },
    );
    element.on_mouse_down(MouseButton::Right, open)
}

pub(crate) fn menued(row: Stateful<Div>, path: &str, view: &Files, cx: Cx) -> Stateful<Div> {
    carries(row, path, view).map(|row| offers(row, On::Entry(path.to_owned()), view, cx))
}

/// A row of what is at `path`, carried out of the list by its address.
pub(crate) fn carries(row: Stateful<Div>, path: &str, view: &Files) -> Stateful<Div> {
    row.when_some(link(&view.chain, path), |row, address| {
        row.resource(address)
    })
}

pub(super) fn room(list: Stateful<Div>, on: On, view: &Files, cx: Cx) -> Stateful<Div> {
    let waits = waits(view, &on);
    offers(list, on, view, cx).when(waits, |list| list.relative().child(anchor(cx).h(px(1.))))
}

pub(super) fn opens(row: Stateful<Div>, on: On, view: &Files, cx: Cx) -> Stateful<Div> {
    let keyed = on.clone();
    let keys = cx.listener(move |view: &mut Files, event: &KeyDownEvent, window, cx| {
        if design::asks_for_menu(&event.keystroke) {
            view.open_menu(keyed.clone(), None, window, cx)
        }
    });
    offers(row, on, view, cx)
        .block_mouse_except_scroll()
        .on_key_down(keys)
}

fn is_over(view: &Files, on: &On) -> bool {
    matches!(&view.sheet, Some(Sheet::Menu(menu)) if menu.on == *on)
}

fn waits(view: &Files, on: &On) -> bool {
    matches!(
        &view.sheet,
        Some(Sheet::Menu(Menu { on: waiting, at: None, .. })) if waiting == on
    )
}

fn anchor(cx: Cx) -> impl IntoElement + Styled {
    let placed = cx.listener(|view: &mut Files, bounds: &Bounds<Pixels>, window, cx| {
        view.place_menu(*bounds, window, cx)
    });
    sensor("files-menu-anchor", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(placed)
}

fn offers(row: Stateful<Div>, on: On, view: &Files, cx: Cx) -> Stateful<Div> {
    if view.in_a_card {
        return row;
    }
    let asked = on.clone();
    let show = cx.listener(move |view: &mut Files, _: &(), window, cx| {
        view.open_menu(asked.clone(), None, window, cx)
    });
    let is_a_row = matches!(on, On::Entry(_) | On::Place { .. });
    let is_open = is_a_row && is_over(view, &on);
    let is_waiting = is_a_row && waits(view, &on);
    let ground = cx.global::<Theme>().surface;
    pointed(design::under_its_menu(row, is_open, ground), on, cx)
        .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
            show(&(), window, app)
        })
        .when(is_waiting, |row| row.relative().child(anchor(cx)))
}
