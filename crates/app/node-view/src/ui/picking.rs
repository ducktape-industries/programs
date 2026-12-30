//! The picker that finds, by name, whom else a program on the reader's computer is to answer.
use view::Div;
use view::design::{Ladder, PickerList};
use view::prelude::*;

use crate::Nodes;
use crate::whom::PICK;

pub(super) fn picks(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let toggled = cx.listener(|view: &mut Nodes, _: &(), _, cx| view.toggle_whom_picker(cx));
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let control = design::picker(
        PICK,
        say!(add_someone_else),
        say!(add_someone_else),
        ladder,
        theme,
        toggled,
    )
    .open(view.owned.picking.is_some());
    let list = list(view, ladder, theme, cx);
    design::picker_with(control, list).children(anchor(view, cx))
}

fn anchor(view: &Nodes, cx: &mut Context<Nodes>) -> Option<impl IntoElement + use<>> {
    let open = view.owned.picking.as_ref()?;
    let placed = cx.listener(|view: &mut Nodes, bounds: &Bounds<Pixels>, window, cx| {
        view.place_whom_picker(*bounds, window, cx);
    });
    open.over.is_none().then(|| {
        let anchor = SharedString::from(format!("{PICK}-anchor"));
        sensor(anchor, div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    })
}

fn list(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<PickerList> {
    let open = view.owned.picking.as_ref()?;
    let people = &view.owned.people;
    let moved = cx.processor(|view: &mut Nodes, index: usize, _, cx| {
        view.move_in_whom_picker(index, cx);
    });
    let entered = cx.listener(|view: &mut Nodes, _: &(), _, cx| view.enter_whom_picker(cx));
    let closed = cx.listener(|view: &mut Nodes, _: &(), _, cx| view.toggle_whom_picker(cx));
    let again = cx.listener(|view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.look_for_whom_again(window, cx);
    });
    let mut list = design::picker_list(
        PICK,
        say!(add_someone_else),
        open.over?,
        &open.search,
        &open.scroll,
        ladder,
        theme,
    )
    .placeholder(say!(search_by_name))
    .active(open.active)
    .sought(people.is_of(&open.typed()), move |window, app| {
        entered(&(), window, app);
    })
    .refused(people.refused(), again)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app));
    for account in view.may_be_picked() {
        let pick = cx.listener(move |view: &mut Nodes, _: &(), _, cx| {
            view.lets_in(account, cx);
        });
        let id = SharedString::from(format!("{PICK}-{account}"));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        list = list.choice(design::picker_choice(
            id,
            view.account_name(account),
            pressed,
        ));
    }
    Some(list)
}
