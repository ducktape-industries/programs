//! The page that cards are carried over: where its places are is heard as it is drawn, and the card under
//! a pressed pointer is drawn over them, wherever that goes.
use view::prelude::*;
use view::{AnchoredPositionMode, Div, Point, Stateful};

use crate::Tables;

/// What stays of a card in its place while it is carried.
const LEFT_BEHIND: f32 = 0.32;

fn hears_where(
    id: impl Into<ElementId>,
    keeps: impl Fn(&mut Tables, Bounds<Pixels>, &mut Context<Tables>) + 'static,
    cx: &Context<Tables>,
) -> AnyElement {
    let heard = cx.listener(move |view: &mut Tables, at: &Bounds<Pixels>, _, cx| {
        keeps(view, *at, cx);
    });
    sensor(id, div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard)
        .into_any_element()
}

/// Marks what the places fill that cards are put down at.
pub(super) fn places(field: Div, cx: &Context<Tables>) -> Div {
    let keeps = |view: &mut Tables, bounds: Bounds<Pixels>, cx: &mut Context<Tables>| {
        let was = view.open.carry.field.replace(bounds);
        if was.map(|was| was.size) != Some(bounds.size) {
            cx.notify();
        }
        view.sees_stacks(cx);
    };
    (field.relative()).child(hears_where("tables-places", keeps, cx))
}

/// Lets a card be carried from the place it stands at.
pub(super) fn card(
    view: &Tables,
    row: u64,
    from: usize,
    card: Stateful<Div>,
    cx: &Context<Tables>,
) -> Stateful<Div> {
    let card = match view.row_link(row) {
        Some(link) => card.resource(link),
        None => card,
    };
    if !view.carries_cards() {
        return card;
    }
    let holds = cx.listener(move |view: &mut Tables, press: &MouseDownEvent, _, cx| {
        view.takes_hold(row, from, press.position, cx);
    });
    let drawn = view.open.carry.holds(row).then(|| {
        let keeps = |view: &mut Tables, bounds, _: &mut Context<Tables>| {
            let held = view.open.carry.held.as_mut();
            if let Some(held) = held.filter(|held| held.drawn.is_none()) {
                held.drawn = Some(bounds);
            }
        };
        hears_where("tables-taken-from", keeps, cx)
    });
    card.on_mouse_down(MouseButton::Left, holds)
        .children(drawn)
        .when(view.open.carry.is_lifted(row), |card| {
            card.opacity(LEFT_BEHIND)
        })
}

/// `page` with what is carried over it. `lifted` draws the card of a row.
pub(super) fn over(
    view: &Tables,
    page: impl IntoElement,
    lifted: impl FnOnce(u64) -> AnyElement,
    cx: &Context<Tables>,
) -> AnyElement {
    let seen = |view: &mut Tables, bounds, cx: &mut Context<Tables>| {
        view.open.carry.seen = Some(bounds);
        view.sees_stacks(cx);
    };
    let page = div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(hears_where("tables-seen", seen, cx))
        .child(page);
    let Some(held) = &view.open.carry.held else {
        return page.into_any_element();
    };
    let follows = || {
        cx.listener(|view: &mut Tables, moved: &MouseMoveEvent, _, cx| view.carries_on(moved, cx))
    };
    let lets_go =
        || cx.listener(|view: &mut Tables, up: &MouseUpEvent, _, cx| view.lets_go(up.position, cx));
    let page = page
        .on_mouse_move(follows())
        .on_mouse_up(MouseButton::Left, lets_go());
    if view.open.carry.lifted().is_none() {
        return page.into_any_element();
    }
    let whole = cx.measure(|size| size);
    let card = held.at().zip(view.open.carry.seen).map(|(at, seen)| {
        let from = at.origin - seen.origin;
        div()
            .id("tables-lifted")
            .absolute()
            .left(from.x)
            .top(from.y)
            .w(at.size.width)
            .h(at.size.height)
            .child(lifted(held.row))
    });
    let everywhere = div()
        .id("tables-carried")
        .w(whole.width)
        .h(whole.height)
        .cursor_grabbing()
        .block_mouse_except_scroll()
        .on_mouse_move(follows())
        .on_mouse_up(MouseButton::Left, lets_go())
        .on_mouse_up_out(MouseButton::Left, lets_go());
    let everywhere = anchored()
        .position(Point::default())
        .position_mode(AnchoredPositionMode::Window)
        .child(everywhere);
    page.children(card)
        .child(deferred(everywhere))
        .into_any_element()
}
