//! What a writer does to the table their caret is in, in words: a row or a column more or less beside
//! the caret's cell. A pointer finds them under the table, and the page's undo with them while the
//! last thing done was a deletion there; a finger finds them on the bar over the keyboard.
use pages_contract::BlockId;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::doc::{Ask, Way};
use crate::{Cx, Kit, Pages, words};

const ASKS: [(Ask, &str, Words); 4] = [
    (Ask::AddRow, "pages-table-add-row", words::ADD_ROW),
    (Ask::AddColumn, "pages-table-add-column", words::ADD_COLUMN),
    (Ask::DeleteRow, "pages-table-delete-row", words::DELETE_ROW),
    (
        Ask::DeleteColumn,
        "pages-table-delete-column",
        words::DELETE_COLUMN,
    ),
];

pub(super) fn on_the_bar(view: &Pages, cx: Cx, k: &Kit) -> Option<Vec<AnyElement>> {
    view.cell_in_hand()?;
    let drawn = ASKS.into_iter().map(|(ask, id, label)| {
        let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.reshape(ask, window, cx)
        });
        let button = div()
            .id(id)
            .role(Role::Button)
            .focusable()
            .aria_label(label)
            .flex_none()
            .h(k.ladder.control)
            .min_w(k.ladder.control)
            .px(space::XS)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .text_type(k.ladder.secondary)
            .text_color(k.theme.foreground)
            .on_click(press)
            .children(label.said().split(' '));
        design::pressed_row(button, &k.ladder).into_any_element()
    });
    Some(drawn.collect())
}

pub(super) fn foot(view: &Pages, table: BlockId, cx: Cx, k: &Kit) -> Option<Stateful<Div>> {
    let is_in_hand = view.cell_in_hand().is_some_and(|cell| cell.row() == table);
    let doc = view.doc.as_ref().filter(|_| is_in_hand);
    let has_deleted = doc.is_some_and(|doc| doc.last_deleted_from(table));
    let undo = cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
        view.take_back(Way::Back, window, cx);
        view.goes_on_writing(event, window);
    });
    let undo = design::button(
        "pages-table-undo-delete",
        words::UNDO_DELETE,
        &k.ladder,
        &k.theme,
        undo,
    );
    let undo = div().flex_none().child(undo.kind(design::Kind::Quiet));
    let asks = ASKS.into_iter().filter(|_| is_in_hand);
    let foot = div()
        .id(ElementId::Name(format!("pages-table-{table}-foot").into()))
        .h(k.ladder.control)
        .flex()
        .items_center()
        .gap(space::XS)
        .overflow_x_scroll()
        .children(asks.map(|(ask, id, label)| {
            let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
                view.reshape(ask, window, cx)
            });
            let button = design::button(id, label, &k.ladder, &k.theme, press);
            div().flex_none().child(button.kind(design::Kind::Quiet))
        }))
        .children(has_deleted.then_some(undo));
    (!k.ladder.touch).then_some(foot)
}
