//! What a drag over a page chooses, step by step as the pointer goes, and what copying and
//! deleting it then does.
use super::*;
use crate::hand::field_id;
use view::methods::ClipboardWrite;

const PAPER: &str = "pages-paper";
const FIRST: u64 = 5;
const DIVIDER: u64 = 6;
const TABLE: u64 = 7;
const CELL: u64 = 11;
const TOGGLE: u64 = 12;
const INSIDE: u64 = 13;
const EMBED: u64 = 14;
const LAST: u64 = 15;

fn moving_day() -> Tree {
    let block = |id, parent, kind, text: &str| pages::PageBlock {
        id,
        parent,
        pos: vec![id as u8 + 1],
        kind,
        text: text.into(),
        marks: Vec::new(),
        checked: false,
        rev: 1,
        by: 15,
    };
    let table = pages::Kind::Table {
        aligns: vec![String::new()],
    };
    let toggle = pages::Kind::Toggle { open: true };
    let embed = pages::Kind::Embed {
        link: "duck://catnet-b5b6ea90/@ducktape-industries/files/shared/design/x.grida/frame-1"
            .into(),
        show: pages::Show::Picture,
    };
    Tree::of(vec![
        block(pages::TITLE, None, pages::Kind::Title, "Moving day"),
        block(FIRST, None, pages::Kind::Paragraph, "The van comes at ten"),
        block(DIVIDER, None, pages::Kind::Divider, ""),
        block(TABLE, None, table, ""),
        block(8, Some(TABLE), pages::Kind::Row, ""),
        block(9, Some(8), pages::Kind::Cell, "Room"),
        block(10, Some(TABLE), pages::Kind::Row, ""),
        block(CELL, Some(10), pages::Kind::Cell, "Kitchen"),
        block(TOGGLE, None, toggle, "What goes last"),
        block(INSIDE, Some(TOGGLE), pages::Kind::Paragraph, "The kettle"),
        block(EMBED, None, embed, ""),
        block(LAST, None, pages::Kind::Paragraph, "Keys go to Kevin"),
    ])
}

fn opened() -> (TestAppContext, Entity<Pages>) {
    let (cx, pages) = paged(1800., false, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, moving_day()), 100));
    });
    cx.host().never::<view::methods::Submit<pages::Pages>>();
    (cx, pages)
}

fn row(block: u64) -> String {
    format!("pages-row-{block}")
}

fn goes_over(cx: &mut TestAppContext, key: &str) {
    let held = MouseMoveEvent {
        pressed_button: Some(MouseButton::Left),
        ..Default::default()
    };
    cx.simulate_mouse_move(key, held);
    cx.run_until_parked();
}

fn chosen(cx: &mut TestAppContext, pages: &Entity<Pages>) -> Vec<u64> {
    cx.update(pages, |view, _, _| view.open_page.selected.ids().to_vec())
}

#[test]
fn a_drag_takes_every_block_it_goes_over_those_with_no_words_among_them() {
    let (mut cx, pages) = opened();
    cx.simulate_mouse_down(&field_id(FIRST), MouseDownEvent::default());
    let whole = [FIRST, DIVIDER, TABLE, TOGGLE, INSIDE, EMBED, LAST];
    for (key, taken) in [
        (row(DIVIDER), 2),
        ("pages-row-7-8".to_owned(), 3),
        (field_id(CELL), 3),
        (field_id(TOGGLE), 4),
        (field_id(INSIDE), 5),
        (row(EMBED), 6),
        (field_id(LAST), 7),
        (field_id(CELL), 3),
        (row(DIVIDER), 2),
    ] {
        goes_over(&mut cx, &key);
        assert_eq!(chosen(&mut cx, &pages), whole[..taken], "over {key}");
    }
}

#[test]
fn a_drag_may_begin_on_a_divider_or_in_a_table() {
    for (from, key) in [(DIVIDER, row(DIVIDER)), (TABLE, field_id(CELL))] {
        let (mut cx, pages) = opened();
        cx.simulate_mouse_down(&key, MouseDownEvent::default());
        goes_over(&mut cx, &field_id(FIRST));
        let taken = chosen(&mut cx, &pages);
        assert_eq!((taken.first(), taken.last()), (Some(&FIRST), Some(&from)));
    }
}

#[test]
fn what_a_drag_chose_is_copied_as_the_page_writes_it_with_nothing_twice() {
    let (mut cx, pages) = opened();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_focus(&field_id(FIRST));
    cx.simulate_mouse_down(&field_id(FIRST), MouseDownEvent::default());
    goes_over(&mut cx, &field_id(LAST));
    cx.simulate_mouse_up(&field_id(LAST), MouseUpEvent::default());
    let written = cx.update(&pages, |view, _, _| {
        view.doc.as_ref().expect("the page is open").markdown()
    });
    assert_eq!(cx.focused().and_then(Node::key), Some(PAPER));
    cx.simulate_key_down(PAPER, "ctrl-c");
    cx.run_until_parked();
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied.len(), 1);
    assert_eq!(format!("# Moving day\n\n{}\n", copied[0]), written);
}

#[test]
fn deleting_what_a_drag_into_a_toggle_chose_leaves_the_caret_above_it() {
    let (mut cx, pages) = opened();
    cx.simulate_focus(&field_id(FIRST));
    cx.simulate_mouse_down(&field_id(FIRST), MouseDownEvent::default());
    goes_over(&mut cx, &field_id(INSIDE));
    cx.simulate_mouse_up(&field_id(INSIDE), MouseUpEvent::default());
    cx.simulate_key_down(PAPER, "delete");
    cx.run_until_parked();
    let left = cx.update(&pages, |view, _, _| {
        view.doc.as_ref().expect("the page is open").order()
    });
    assert_eq!(left, [pages::TITLE, EMBED, LAST]);
    let in_title = field_id(pages::TITLE);
    assert_eq!(cx.focused().and_then(Node::key), Some(in_title.as_str()));
}
