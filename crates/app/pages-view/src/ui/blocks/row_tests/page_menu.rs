//! The menu a page's title opens under a finger: what each of its rows does, seen where it was pressed.
use view::methods::ClipboardWrite;

use super::*;
use crate::{more, words};

const TITLE: &str = "pages-page-open";

fn pressed(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn with_its_menu_open() -> TestAppContext {
    let mut cx = discussed_on(390., true, |_| {});
    assert!(cx.find(more::SHEET).is_none());
    pressed(&mut cx, TITLE);
    assert!(cx.find(more::SHEET).is_some());
    assert_eq!(cx.interactivity(TITLE).aria.expanded, Some(true));
    cx
}

#[test]
fn copy_as_markdown_answers_in_its_row() {
    let mut cx = with_its_menu_open();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    pressed(&mut cx, more::COPY_ITEM);
    assert_eq!(cx.host().requests::<ClipboardWrite>().len(), 1);
    assert_eq!(cx.answers(), [(1, words::COPIED.said())]);
    assert!(cx.find(more::SHEET).is_some());
}

#[test]
fn find_in_page_takes_the_menus_place_with_the_keyboard_in_its_field() {
    let mut cx = with_its_menu_open();
    pressed(&mut cx, more::FIND_ITEM);
    assert!(cx.find(more::SHEET).is_none());
    assert_eq!(
        cx.focused().and_then(view::wire::Node::key),
        Some(crate::find::FIELD)
    );
}

#[test]
fn history_and_the_question_before_a_page_is_deleted_take_the_menus_place() {
    let mut cx = with_its_menu_open();
    pressed(&mut cx, more::HISTORY_ITEM);
    assert!(cx.find(more::SHEET).is_none());
    assert!(cx.find("pages-history-sheet").is_some());
    let mut cx = with_its_menu_open();
    pressed(&mut cx, more::REMOVE_ITEM);
    assert!(cx.find(more::SHEET).is_none());
    assert!(cx.find("pages-remove-confirm").is_some());
}

#[test]
fn a_page_someone_else_made_is_not_offered_for_deletion() {
    let mut cx = discussed_on(390., true, |view| view.me = Some(17));
    pressed(&mut cx, TITLE);
    assert!(cx.find(more::COPY_ITEM).is_some());
    assert!(cx.find(more::REMOVE_ITEM).is_none());
}
