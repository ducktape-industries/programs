//! A page's `mermaid` and `json-render` blocks under a pointer and a finger: each draws in place as its
//! picture, its source behind the switch and under the caret, and one that does not read leaves the
//! paragraphs around it drawn.
use view::methods::{MeasureText, NamedSubmit};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::Pages;
use crate::doc::Doc;
use crate::hand::field_id;
use crate::sync::{Sync, Tree};

const CHAIN: &str = "dognet#b5b6ea90";
const FLOW: &str = "flowchart LR\n  A[Start] --> B[End]";
const LONGER: &str = "flowchart LR\n  A[Start] --> B[End] --> C[Later]";
const SCREEN: &str = r#"{"root":"card","elements":{
    "card":{"type":"Card","props":{"title":"Pinger"},"children":["send"]},
    "send":{"type":"Button","props":{"label":"Ping"},"on":{"press":{"action":"op","params":{"program":"nothing","op":{"ping":{}}}}}}
}}"#;

fn page() -> pages::Page {
    pages::Page {
        id: 1,
        place: pages::Place::Shared,
        parent: None,
        by: 15,
        made: 0,
        seq: 0,
    }
}

fn block(id: u64, kind: pages::Kind, text: &str, pos: u8) -> pages::PageBlock {
    pages::PageBlock {
        id,
        parent: None,
        pos: vec![pos],
        kind,
        text: text.into(),
        marks: Vec::new(),
        checked: false,
        rev: 1,
        by: 15,
    }
}

fn shown(cx: &mut TestAppContext, pages: &Entity<Pages>, tree: Tree, seq: u64) {
    cx.update(pages, |view, _, cx| {
        view.me = Some(15);
        view.doc = Some(Doc::of(page(), Sync::of(seq, 0, tree), 100));
        view.chain = CHAIN.into();
        cx.notify();
    });
    cx.run_until_parked();
}

fn focused(cx: &mut TestAppContext, pages: &Entity<Pages>, row: Option<u64>) {
    cx.update(pages, |view, _, cx| {
        view.open_page.focus = crate::focus::Focus::on(row);
        cx.notify();
    });
    cx.run_until_parked();
}

fn code(id: u64, lang: &str, text: &str, pos: u8) -> pages::PageBlock {
    block(id, pages::Kind::Code { lang: lang.into() }, text, pos)
}

fn tree(diagram: &str, screen: &str) -> Tree {
    Tree::of(vec![
        block(pages::TITLE, pages::Kind::Title, "T", 1),
        block(5, pages::Kind::Paragraph, "앞 문단", 2),
        code(6, "mermaid", diagram, 3),
        code(7, "json-render", screen, 4),
        code(8, "rust", "fn main() {}", 5),
        block(9, pages::Kind::Paragraph, "뒤 문단", 6),
    ])
}

fn fence(row: u64) -> String {
    format!("pages-1-row-{row}-fence")
}

fn roomed(cx: &mut TestAppContext) {
    let room = format!("{}-room", fence(6));
    cx.simulate_bounds(&room, (0., 0.), (100_000., 400.));
    cx.run_until_parked();
}

fn opened(touch: bool, tree: Tree) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<pages::Pages>>();
    cx.host().never::<Query<identity_role::Contract>>();
    cx.host().never::<Query<chat::Chat>>();
    cx.host().never::<Query<programs_role::Contract>>();
    cx.host().measure_text();
    let pages = cx.open::<Pages>();
    cx.simulate_touch(touch);
    shown(&mut cx, &pages, tree, 1);
    (cx, pages)
}

fn clicked(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn as_source(cx: &TestAppContext, row: u64) -> bool {
    cx.find(&field_id(row)).is_some()
}

#[test]
fn a_pages_pictures_draw_in_place_and_their_switch_shows_the_source_to_edit() {
    for touch in [false, true] {
        let (mut cx, _) = opened(touch, tree(FLOW, SCREEN));
        roomed(&mut cx);
        for shown in ["Start", "End", "Pinger", "앞 문단", "뒤 문단"] {
            assert!(cx.has_text(shown), "{shown}: {:?}", cx.texts());
        }
        assert!(!as_source(&cx, 6) && !as_source(&cx, 7) && as_source(&cx, 8));
        for row in [6, 7] {
            clicked(&mut cx, &format!("{}-switch", fence(row)));
            assert!(as_source(&cx, row), "{row}: {:?}", cx.texts());
            clicked(&mut cx, &format!("{}-switch", fence(row)));
            assert!(!as_source(&cx, row), "{row}: {:?}", cx.texts());
        }
        assert_eq!(cx.host().requests::<MeasureText>().len(), 1);
    }
}

#[test]
fn a_pages_screen_sends_its_op_only_once_the_reader_approves_it() {
    let (mut cx, _) = opened(false, tree(FLOW, SCREEN));
    clicked(&mut cx, &format!("{}-send", fence(7)));
    assert!(cx.has_text("Send an op to nothing?"), "{:?}", cx.texts());
    clicked(&mut cx, &format!("{}-approval-cancel", fence(7)));
    assert!(!cx.has_text("Send an op to nothing?"), "{:?}", cx.texts());
    clicked(&mut cx, &format!("{}-send", fence(7)));
    assert!(cx.has_text("Send an op to nothing?"), "{:?}", cx.texts());
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
}

#[test]
fn a_block_that_does_not_read_keeps_its_source_and_the_blocks_around_it() {
    let broken = "stateDiagram-v2\n  대기 --> 진행\n  대기 -- 진행";
    let (cx, _) = opened(false, tree(broken, r#"{"root":"card""#));
    assert!(cx.has_text("앞 문단") && cx.has_text("뒤 문단"));
    for row in [6, 7] {
        assert!(as_source(&cx, row), "{:?}", cx.texts());
        assert!(cx.find(&format!("{}-failed", fence(row))).is_some());
    }
    let texts = cx.texts();
    let named = texts.iter().any(|text| text.contains("line 3"));
    assert!(named, "the block says which line: {texts:?}");
}

#[test]
fn a_block_the_reader_edits_stays_on_its_source_until_the_caret_leaves_it() {
    let (mut cx, pages) = opened(false, tree(FLOW, SCREEN));
    roomed(&mut cx);
    focused(&mut cx, &pages, Some(6));
    shown(&mut cx, &pages, tree(LONGER, SCREEN), 2);
    assert!(as_source(&cx, 6) && !as_source(&cx, 7));
    let asked = |cx: &TestAppContext| cx.host().requests::<MeasureText>().len();
    assert_eq!(asked(&cx), 1, "nothing is laid out while edited");
    focused(&mut cx, &pages, None);
    assert!(!as_source(&cx, 6));
    assert!(cx.has_text("Later"), "{:?}", cx.texts());
}
