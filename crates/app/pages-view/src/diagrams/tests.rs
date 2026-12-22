use view::prelude::*;
use view::testing::TestAppContext;

use crate::Pages;
use crate::diagrams::{Shown, Zoom};
use crate::doc::Doc;
use crate::sync::{Sync, Tree};

const CHAIN: &str = "dognet#b5b6ea90";
const FLOW: &str = "flowchart LR\n  A[Start] --> B[End]";
const OTHER: &str = "flowchart LR\n  C[Here] --> D[There]";
const EDITED: &str = "flowchart LR\n  A[Start] --> B[End] --> C[Later]";
const ROOMY: f32 = 100_000.;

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

fn blocks(lang: &str, first: &str) -> Tree {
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

fn room_of(block: u64) -> String {
    format!("pages-diagram-{block}-room")
}

fn roomed(cx: &mut TestAppContext, block: u64, width: f32) {
    cx.simulate_bounds(&room_of(block), (0., 0.), (width, 400.));
    cx.run_until_parked();
}

fn every_room_heard(cx: &mut TestAppContext) {
    for block in [6, 7] {
        if cx.find(&room_of(block)).is_some() {
            roomed(cx, block, ROOMY);
        }
    }
}

fn opened_unroomed(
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

fn opened_with(
    lang: &str,
    first: &str,
    host: fn(&TestAppContext),
) -> (TestAppContext, Entity<Pages>) {
    let (mut cx, pages) = opened_unroomed(lang, first, host);
    every_room_heard(&mut cx);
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

fn true_width(cx: &mut TestAppContext, pages: &Entity<Pages>) -> f32 {
    cx.update(pages, |view, _, _| match view.diagram(6, FLOW).shown {
        Some(Shown::Drawn(drawing)) => drawing.width,
        shown => panic!("not drawn: {shown:?}"),
    })
}

fn zoom(cx: &mut TestAppContext, pages: &Entity<Pages>) -> Option<Zoom> {
    cx.update(pages, |view, _, _| view.diagram(6, FLOW).zoom)
}

fn drawn_width(cx: &TestAppContext) -> f32 {
    view::testing::drawn_px(cx.style("pages-diagram-6-drawing").size.width)
        .expect("the drawing draws its own width")
}

fn near(one: f32, other: f32) -> bool {
    (one - other).abs() <= 1e-3 * other.abs().max(1.)
}

fn pinched(cx: &mut TestAppContext, delta: f32) {
    let pinch = PinchEvent {
        delta,
        ..Default::default()
    };
    cx.simulate_pinch("pages-diagram-6", pinch);
    cx.run_until_parked();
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
    assert!(cx.has_text("Start"), "its room is kept: {:?}", cx.texts());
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
fn a_diagram_it_cannot_read_leaves_the_paragraphs_around_it_drawn() {
    let broken = "stateDiagram-v2\n  대기 --> 진행\n  대기 -- 진행";
    let (mut cx, pages) = opened("mermaid");
    let mermaid = || pages::Kind::Code {
        lang: "mermaid".into(),
    };
    let page = Tree::of(vec![
        block(pages::TITLE, pages::Kind::Title, "T", 1),
        block(8, pages::Kind::Paragraph, "앞 문단", 2),
        block(6, mermaid(), broken, 3),
        block(9, pages::Kind::Paragraph, "뒤 문단", 4),
        block(7, mermaid(), OTHER, 5),
    ]);
    shown(&mut cx, &pages, page, 2);
    every_room_heard(&mut cx);
    assert!(cx.has_text("앞 문단") && cx.has_text("뒤 문단"));
    assert!(failed(&cx, 6) && !drawn(&cx, 6));
    let texts = cx.texts();
    assert!(
        texts.iter().any(|text| text.contains("line 3")),
        "the block says which line: {texts:?}"
    );
    assert!(cx.has_text(broken), "and keeps its source: {texts:?}");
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
fn a_drawing_waits_for_the_room_layout_gives_it_and_then_fills_that_width() {
    let (mut cx, pages) = opened_unroomed("mermaid", FLOW, measures);
    assert!(drawn(&cx, 6));
    assert!(!cx.has_text("Start"), "nothing is drawn before layout");
    let width = true_width(&mut cx, &pages);
    roomed(&mut cx, 6, width / 4.);
    assert!(cx.has_text("Start"), "{:?}", cx.texts());
    assert!(near(drawn_width(&cx), width / 4.), "{}", drawn_width(&cx));
    roomed(&mut cx, 6, width / 2.);
    assert!(near(drawn_width(&cx), width / 2.), "a wider room refits it");
}

#[test]
fn a_drawing_narrower_than_its_room_keeps_its_true_size_and_offers_no_zoom() {
    let (mut cx, pages) = opened_unroomed("mermaid", FLOW, measures);
    let width = true_width(&mut cx, &pages);
    roomed(&mut cx, 6, width * 2.);
    assert!(near(drawn_width(&cx), width));
    assert!(cx.find("pages-diagram-6-grow").is_none());
    assert!(cx.find("pages-diagram-6-shrink").is_none());
}

#[test]
fn the_buttons_zoom_between_the_rooms_width_and_the_true_size() {
    let (mut cx, pages) = opened_unroomed("mermaid", FLOW, measures);
    let width = true_width(&mut cx, &pages);
    roomed(&mut cx, 6, width / 4.);
    let at = |zoom: Option<Zoom>| zoom.map(|zoom| zoom.scale).unwrap();
    cx.simulate_click("pages-diagram-6-grow");
    cx.run_until_parked();
    assert!(near(at(zoom(&mut cx, &pages)), 0.5));
    assert!(
        near(drawn_width(&cx), width / 2.),
        "wider than its room, it scrolls"
    );
    cx.simulate_click("pages-diagram-6-grow");
    cx.run_until_parked();
    assert!(
        near(at(zoom(&mut cx, &pages)), 1.),
        "no larger than its true size"
    );
    assert!(!zoom(&mut cx, &pages).unwrap().grows());
    cx.simulate_click("pages-diagram-6-shrink");
    cx.run_until_parked();
    cx.simulate_click("pages-diagram-6-shrink");
    cx.run_until_parked();
    assert!(
        near(at(zoom(&mut cx, &pages)), 0.25),
        "no smaller than its room"
    );
    assert!(!zoom(&mut cx, &pages).unwrap().shrinks());
    assert!(near(drawn_width(&cx), width / 4.));
    roomed(&mut cx, 6, width / 8.);
    assert!(
        near(drawn_width(&cx), width / 8.),
        "zoomed back to fit, it follows a narrower room"
    );
}

#[test]
fn a_pinch_zooms_by_its_delta_within_the_same_ends() {
    let (mut cx, pages) = opened_unroomed("mermaid", FLOW, measures);
    let width = true_width(&mut cx, &pages);
    roomed(&mut cx, 6, width / 4.);
    pinched(&mut cx, 1.);
    assert!(near(zoom(&mut cx, &pages).unwrap().scale, 0.5));
    pinched(&mut cx, 3.);
    assert!(near(zoom(&mut cx, &pages).unwrap().scale, 1.));
    pinched(&mut cx, -0.9);
    assert!(near(zoom(&mut cx, &pages).unwrap().scale, 0.25));
}
