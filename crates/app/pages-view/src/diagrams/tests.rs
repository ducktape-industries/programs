use view::prelude::*;
use view::testing::TestAppContext;

use crate::Pages;
use crate::doc::Doc;
use crate::sync::{Sync, Tree};

const CHAIN: &str = "dognet#b5b6ea90";
const FLOW: &str = "flowchart LR\n  A[Start] --> B[End]";
const OTHER: &str = "flowchart LR\n  C[Here] --> D[There]";
const EDITED: &str = "flowchart LR\n  A[Start] --> B[End] --> C[Later]";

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
        block(7, code(), OTHER, 3),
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

fn measures(cx: &TestAppContext) {
    cx.host().handle::<MeasureText>(|runs| {
        Ok((runs.iter())
            .map(|run| TextSize {
                width: run.text.len() as f32 * run.size * 0.6,
                height: run.size * 1.6,
            })
            .collect())
    });
}

fn refuses(cx: &TestAppContext) {
    cx.host()
        .refuse::<MeasureText>("unknown_request", "a host before level 60");
}

fn opened_with(
    lang: &str,
    first: &str,
    host: fn(&TestAppContext),
) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<pages::Pages>>();
    cx.host().never::<Query<identity::Identity>>();
    cx.host().never::<Query<chat::Chat>>();
    host(&cx);
    let pages = cx.open::<Pages>();
    shown(&mut cx, &pages, blocks(lang, first), 1);
    (cx, pages)
}

fn opened(lang: &str) -> (TestAppContext, Entity<Pages>) {
    opened_with(lang, FLOW, measures)
}

fn drawn(cx: &TestAppContext, block: u64) -> bool {
    cx.find(&format!("pages-diagram-{block}")).is_some()
}

fn failed(cx: &TestAppContext, block: u64) -> bool {
    cx.find(&format!("pages-diagram-{block}-failed")).is_some()
}

fn asked(cx: &TestAppContext) -> Vec<Vec<String>> {
    (cx.host().requests::<MeasureText>().iter())
        .map(|runs| runs.iter().map(|run| run.text.clone()).collect())
        .collect()
}

#[test]
fn every_mermaid_block_draws_in_place_after_one_measure_of_its_labels() {
    let (cx, _) = opened("mermaid");
    assert!(drawn(&cx, 6) && drawn(&cx, 7));
    for label in ["Start", "End", "Here", "There"] {
        assert!(cx.has_text(label), "{label}: {:?}", cx.texts());
    }
    assert_eq!(asked(&cx), [["End", "Here", "Start", "There"]]);
}

#[test]
fn a_block_in_another_language_stays_code_and_asks_nothing() {
    let (cx, _) = opened("rust");
    assert!(!drawn(&cx, 6));
    assert!(cx.find("pages-diagram-6-switch").is_none());
    assert!(asked(&cx).is_empty());
}

#[test]
fn the_switch_shows_the_source_and_the_drawing_again() {
    let (mut cx, _) = opened("mermaid");
    cx.simulate_click("pages-diagram-6-switch");
    cx.run_until_parked();
    assert!(!drawn(&cx, 6), "the source shows");
    assert!(drawn(&cx, 7), "only the block switched");
    cx.simulate_click("pages-diagram-6-switch");
    cx.run_until_parked();
    assert!(drawn(&cx, 6));
    assert_eq!(asked(&cx).len(), 1, "the drawing was kept");
}

#[test]
fn a_source_it_cannot_read_shows_its_source_and_why_and_no_other_block_changes() {
    let (cx, _) = opened_with("mermaid", "not a diagram", measures);
    assert!(!drawn(&cx, 6));
    assert!(failed(&cx, 6));
    assert!(cx.find("pages-diagram-6-switch").is_some());
    assert!(drawn(&cx, 7), "the next diagram still draws");
}

#[test]
fn a_refused_measure_shows_each_source_and_why() {
    let (cx, _) = opened_with("mermaid", FLOW, refuses);
    assert!(!drawn(&cx, 6) && !drawn(&cx, 7));
    assert!(failed(&cx, 6) && failed(&cx, 7));
    assert!(!cx.has_text("Start"), "{:?}", cx.texts());
}

#[test]
fn a_block_the_reader_edits_stays_on_its_source_and_only_new_labels_are_measured_after() {
    let (mut cx, pages) = opened("mermaid");
    focused(&mut cx, &pages, Some(6));
    shown(&mut cx, &pages, blocks("mermaid", EDITED), 2);
    assert!(!drawn(&cx, 6), "the field stays while it is edited");
    assert!(drawn(&cx, 7), "only the edited block");
    assert_eq!(asked(&cx).len(), 1, "nothing is laid out while edited");
    focused(&mut cx, &pages, None);
    assert!(drawn(&cx, 6), "left, the edit is drawn");
    assert!(cx.has_text("Later"), "{:?}", cx.texts());
    assert_eq!(asked(&cx)[1], ["Later"]);
}

#[test]
fn the_block_menu_offers_a_mermaid_style_that_draws() {
    let (_, _, make) = (crate::keys::KINDS.iter())
        .find(|(label, _, _)| *label == "Mermaid")
        .expect("a Mermaid style");
    let pages::Kind::Code { lang } = make() else {
        panic!("a mermaid block is a code block");
    };
    assert!(super::draws(&lang));
}
