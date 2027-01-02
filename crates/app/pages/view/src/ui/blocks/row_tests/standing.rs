//! A line stands as it was sent until something it is drawn from moves. Each thing the lines are
//! drawn from is moved here in turn over every kind of line, and the view, checking itself, draws
//! each line that stands again and holds it to what was sent.
use super::*;
use crate::blocks::InHand;
use crate::columns::Sizing;
use crate::discussion::Commenters;
use crate::pointer::Selection;

const PLAIN: u64 = 5;
const TODO: u64 = 6;
const TOGGLE: u64 = 7;
const INSIDE: u64 = 8;
const TABLE: u64 = 9;
const NAME: u64 = 11;
const CELL: u64 = 13;
const EMBED: u64 = 14;
const HEADING: u64 = 15;
const LAST: u64 = 16;
const CANVAS: &str =
    "duck://catnet-b5b6ea90/@ducktape-industries/files/shared/design/x.grida/frame-1";

fn every_kind() -> Tree {
    let block = |id, parent, kind, text: &str| pages::PageBlock {
        id,
        parent,
        pos: vec![id as u8 + 1],
        kind,
        text: text.into(),
        marks: Vec::new(),
        checked: false,
        rev: 1,
        by: 17,
    };
    let embed = pages::Kind::Embed {
        link: CANVAS.into(),
        show: pages::Show::Picture,
    };
    let table = pages::Kind::Table {
        aligns: vec![String::new()],
    };
    Tree::of(vec![
        block(pages::TITLE, None, pages::Kind::Title, "Moving day"),
        block(PLAIN, None, pages::Kind::Paragraph, "Boxes by room"),
        block(TODO, None, pages::Kind::Todo { indent: 0 }, "Call the van"),
        block(
            TOGGLE,
            None,
            pages::Kind::Toggle { open: true },
            "What goes last",
        ),
        block(INSIDE, Some(TOGGLE), pages::Kind::Paragraph, "The kettle"),
        block(TABLE, None, table, ""),
        block(10, Some(TABLE), pages::Kind::Row, ""),
        block(NAME, Some(10), pages::Kind::Cell, "Room"),
        block(12, Some(TABLE), pages::Kind::Row, ""),
        block(CELL, Some(12), pages::Kind::Cell, "Kitchen"),
        block(EMBED, None, embed, ""),
        block(HEADING, None, pages::Kind::Heading(2), "The day itself"),
        block(LAST, None, pages::Kind::Paragraph, "Hand over the keys"),
    ])
}

fn opened(width: f32, touch: bool) -> (TestAppContext, Entity<Pages>) {
    paged(width, touch, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, every_kind()), 100));
        *view.open_page.talk.parts = Loadable::Ready(Vec::new());
    })
}

pub(super) fn hears(view: &mut Pages, seq: u64, change: pages::Change) {
    let event = pages::Event {
        seq,
        height: seq,
        by: 18,
        tag: 9,
        changes: vec![change],
    };
    view.tell_edits(std::iter::once(&event));
    let doc = view.doc.as_mut().expect("the page is open");
    let heard = doc.hear(&event, Some(15), InHand::default());
    assert!(heard.is_ok(), "{heard:?}");
}

pub(super) fn writes_in(block: u64) -> pages::Change {
    pages::Change::Text {
        block,
        rev: 2,
        edits: vec![pages::Splice {
            at: 0,
            delete: 0,
            insert: "Now: ".into(),
        }],
    }
}

/// What the lines are drawn from, moved one thing at a time.
const MOVES: &[fn(&mut Pages)] = &[
    |view| view.accounts.meet([person(17, "chief"), person(18, "kim")]),
    |view| view.open_page.history.changed = Rc::new([(PLAIN, 18), (CELL, 18)].into()),
    |view| view.open_page.history.changed = Rc::default(),
    |view| *view.open_page.talk.parts = Loadable::Ready(vec![heard(PLAIN, 2), heard(TABLE, 1)]),
    |view| {
        let commented = Commenters {
            asked: 2,
            by: vec![18],
        };
        view.open_page.talk.commenters = [(PLAIN, commented)].into();
    },
    |view| view.show_comments(PLAIN),
    |view| view.show_comments(TABLE),
    |view| view.open_page.talk.open = None,
    |view| *view.open_page.talk.parts = Loadable::Ready(vec![heard(NAME, 1), heard(CELL, 12)]),
    |view| {
        let commented = Commenters {
            asked: 12,
            by: vec![18],
        };
        view.open_page.talk.commenters = [(CELL, commented)].into();
    },
    |view| view.show_comments(CELL),
    |view| view.open_page.talk.open = None,
    |view| view.open_page.reveal = Some((CELL, 2)),
    |view| view.open_page.focus = Focus::on(Some(PLAIN)),
    |view| view.open_page.focus = Focus::on(Some(LAST)),
    |view| view.open_page.focus = Focus::on(None),
    |view| view.open_page.selected = Selection::new(PLAIN, TABLE, vec![PLAIN, TODO, TOGGLE, TABLE]),
    |view| view.open_page.selected = Selection::new(PLAIN, TODO, vec![PLAIN, TODO]),
    |view| view.open_page.selected.clear(),
    |view| view.open_page.struck = [TODO].into(),
    |view| view.open_page.struck.clear(),
    |view| view.open_page.reveal = Some((LAST, 1)),
    |view| view.open_page.folding = Some(TOGGLE),
    |view| view.open_page.folding = None,
    |view| view.open_page.sizing = Some(Sizing::begun(TABLE, 0, vec![100.], 40.)),
    |view| {
        view.open_page.table_x.insert(TABLE, 40.);
    },
    |view| {
        view.open_page.table_shows.insert(TABLE, 0);
    },
    |view| view.open_page.sizing = None,
    |view| {
        view.embeds.insert((1, EMBED), true);
    },
    |view| view.in_place.stands(CANVAS),
    |view| hears(view, 1, writes_in(LAST)),
    |view| hears(view, 2, writes_in(INSIDE)),
    |view| hears(view, 3, writes_in(NAME)),
    |view| hears(view, 4, writes_in(CELL)),
    |view| hears(view, 5, writes_in(HEADING)),
    |view| hears(view, 6, pages::Change::Removed { block: PLAIN }),
    |view| view.wide = true,
    |view| view.me = Some(17),
];

fn follows_every_move((mut cx, pages): (TestAppContext, Entity<Pages>)) {
    cx.memo_checks(true);
    cx.simulate_range("pages-rows", 0..12);
    cx.update(&pages, |view, _, cx| {
        view.hears_editing(17, LAST, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(&pages, |view, _, cx| {
        view.open_page.present = Default::default();
        cx.notify();
    });
    cx.run_until_parked();
    for moves in MOVES {
        cx.update(&pages, |view, _, cx| {
            moves(view);
            cx.notify();
        });
        cx.run_until_parked();
    }
    cx.simulate_theme(true);
    cx.run_until_parked();
    cx.simulate_resize(700., 900.);
    cx.run_until_parked();
    assert!(cx.find(&format!("pages-row-{LAST}-words")).is_some());
}

fn follows_every_width(touch: bool, pressed: &str) {
    let (mut cx, pages) = opened(1800., touch);
    cx.memo_checks(true);
    cx.update(&pages, |view, _, cx| {
        view.accounts.meet([person(17, "chief"), person(18, "kim")]);
        view.open_page.history.changed = Rc::new([(CELL, 18), (LAST, 18)].into());
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(PLAIN, 2)]);
        let commented = Commenters {
            asked: 2,
            by: vec![18],
        };
        view.open_page.talk.commenters = [(PLAIN, commented)].into();
        view.hears_editing(17, LAST, cx);
        view.hears_editing(18, NAME, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_mouse_down(pressed, MouseDownEvent::default());
    cx.run_until_parked();
    let commented = format!("pages-row-{PLAIN}-commented-by-18");
    let offered = format!("pages-row-{TABLE}-comment");
    for width in [1000., 700., 390., 1000., 700., 1800.] {
        cx.simulate_resize(width, 900.);
        cx.run_until_parked();
        let holds_faces = width > 864.;
        assert_eq!(cx.find(&commented).is_some(), holds_faces, "{width}");
        let is_offered = cx.find(&offered).is_some();
        assert_eq!(is_offered, !touch | holds_faces, "{width}");
    }
}

#[test]
fn a_line_that_stands_reads_as_one_drawn_now_at_every_width() {
    follows_every_width(false, &format!("pages-row-{PLAIN}"));
}

#[test]
fn a_line_that_stands_under_a_finger_reads_as_one_drawn_now_at_every_width() {
    let a_table_which_takes_the_caret = format!("pages-row-{TABLE}-10");
    follows_every_width(true, &a_table_which_takes_the_caret);
}

#[test]
fn a_line_that_stands_reads_as_one_drawn_now_whatever_moved() {
    follows_every_move(opened(1800., false));
}

#[test]
fn a_line_that_stands_under_a_finger_reads_as_one_drawn_now_whatever_moved() {
    follows_every_move(opened(390., true));
}

#[test]
fn words_found_on_the_page_are_marked_on_lines_that_stood() {
    let (mut cx, _) = opened(1800., false);
    cx.memo_checks(true);
    cx.simulate_focus("pages-block-0");
    cx.simulate_key_down("pages-block-0", "ctrl-f");
    cx.run_until_parked();
    for words in ["ke", "kitchen", "keys"] {
        cx.simulate_input(crate::find::FIELD, words);
        cx.run_until_parked();
        cx.simulate_field_key(crate::find::FIELD, "enter");
        cx.run_until_parked();
    }
    cx.simulate_field_key(crate::find::FIELD, "escape");
    cx.run_until_parked();
    assert!(cx.find(crate::find::FIELD).is_none());
}
