use mermaid_view_contract::{self as frame, Told};
use view::prelude::*;
use view::testing::TestAppContext;
use view::wire::Node;

use crate::Pages;
use crate::doc::Doc;
use crate::sync::{Sync, Tree};

const CHAIN: &str = "dognet#b5b6ea90";
const FLOW: &str = "flowchart LR\n  A --> B";
const EDITED: &str = "flowchart LR\n  A --> C";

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

fn blocks(lang: &str, first: &str) -> Tree {
    let block = |id, kind, text: &str, pos| pages::PageBlock {
        id,
        parent: None,
        pos: vec![pos],
        kind,
        text: text.into(),
        marks: Vec::new(),
        checked: false,
        rev: 1,
        by: 15,
    };
    let code = || pages::Kind::Code { lang: lang.into() };
    Tree::of(vec![
        block(pages::TITLE, pages::Kind::Title, "T", 1),
        block(6, code(), first, 2),
        block(7, code(), FLOW, 3),
    ])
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
        view.focus = row;
        cx.notify();
    });
    cx.run_until_parked();
}

fn opened(lang: &str) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.never::<Query<pages::Pages>>();
    host.never::<Query<identity::Identity>>();
    host.never::<Query<chat::Chat>>();
    let pages = cx.open::<Pages>();
    shown(&mut cx, &pages, blocks(lang, FLOW), 1);
    (cx, pages)
}

fn framed(cx: &TestAppContext, block: u64) -> Option<(String, Vec<u8>)> {
    match cx.find(&format!("pages-diagram-{block}"))? {
        Node::Embed { link, given, .. } => Some((link.clone(), given.clone())),
        _ => None,
    }
}

fn told_failed(cx: &mut TestAppContext, source: &str) {
    let failed = frame::encode(&Told::Failed {
        source: source.into(),
        error: "no such diagram".into(),
    });
    cx.simulate_frame_ask("pages-diagram-6", None, frame::KIND, failed);
    cx.run_until_parked();
}

#[test]
fn a_mermaid_block_shows_its_drawing_framed_first() {
    let (cx, _) = opened("mermaid");
    let (link, given) = framed(&cx, 6).expect("the drawing is framed");
    assert!(link.ends_with("/@ducktape-industries/mermaid"), "{link}");
    assert_eq!(given, FLOW.as_bytes());
}

#[test]
fn a_block_in_another_language_stays_code() {
    let (cx, _) = opened("rust");
    assert_eq!(framed(&cx, 6), None);
}

#[test]
fn the_switch_shows_the_source_and_the_drawing_again() {
    let (mut cx, _) = opened("mermaid");
    cx.simulate_click("pages-diagram-6-switch");
    cx.run_until_parked();
    assert_eq!(framed(&cx, 6), None, "the source shows");
    assert!(framed(&cx, 7).is_some(), "only the block switched");
    cx.simulate_click("pages-diagram-6-switch");
    cx.run_until_parked();
    assert!(framed(&cx, 6).is_some());
}

#[test]
fn a_told_height_holds_its_frame_open() {
    let (mut cx, _) = opened("mermaid");
    let told = frame::encode(&Told::Drawn {
        source: FLOW.into(),
        width: 300.,
        height: 120.,
    });
    cx.simulate_frame_ask("pages-diagram-6", None, frame::KIND, told);
    cx.run_until_parked();
    let least = cx.style("pages-diagram-6").min_size.height;
    assert_eq!(least, Some(px(120.).into()));
}

#[test]
fn a_stopped_drawing_shows_its_source_and_why_and_no_other_block_changes() {
    let (mut cx, _) = opened("mermaid");
    cx.simulate_frame_stopped("pages-diagram-6", "out of fuel");
    cx.run_until_parked();
    assert_eq!(framed(&cx, 6), None, "the source shows");
    assert!(cx.find("pages-diagram-6-failed").is_some());
    assert!(
        cx.texts().iter().any(|text| text.contains("out of fuel")),
        "{:?}",
        cx.texts()
    );
    assert!(framed(&cx, 7).is_some(), "the next diagram still draws");
}

#[test]
fn a_failed_block_keeps_its_switch() {
    let (mut cx, _) = opened("mermaid");
    told_failed(&mut cx, FLOW);
    assert_eq!(framed(&cx, 6), None);
    assert!(cx.find("pages-diagram-6-switch").is_some());
}

#[test]
fn a_source_that_failed_is_drawn_again_once_edited() {
    let (mut cx, pages) = opened("mermaid");
    told_failed(&mut cx, FLOW);
    assert_eq!(framed(&cx, 6), None);
    shown(&mut cx, &pages, blocks("mermaid", EDITED), 2);
    let (_, given) = framed(&cx, 6).expect("an edited source is drawn again");
    assert_eq!(given, EDITED.as_bytes());
}

#[test]
fn a_block_the_reader_edits_stays_on_its_source_until_they_leave_it() {
    let (mut cx, pages) = opened("mermaid");
    told_failed(&mut cx, FLOW);
    focused(&mut cx, &pages, Some(6));
    shown(&mut cx, &pages, blocks("mermaid", EDITED), 2);
    assert_eq!(framed(&cx, 6), None, "the field stays while it is edited");
    assert!(framed(&cx, 7).is_some(), "only the edited block");
    focused(&mut cx, &pages, None);
    let (_, given) = framed(&cx, 6).expect("left, the edit is drawn");
    assert_eq!(given, EDITED.as_bytes());
}

#[test]
fn a_tell_about_a_source_the_block_no_longer_holds_is_ignored() {
    let (mut cx, pages) = opened("mermaid");
    shown(&mut cx, &pages, blocks("mermaid", EDITED), 2);
    told_failed(&mut cx, FLOW);
    let (_, given) = framed(&cx, 6).expect("the block's own source is still drawn");
    assert_eq!(given, EDITED.as_bytes());
    assert!(cx.find("pages-diagram-6-failed").is_none());
}
