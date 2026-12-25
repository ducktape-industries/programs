//! A mermaid block: its labels measured once, its drawing fitted to its room and zoomed there, its
//! source, and why one does not draw.
use view::methods::MeasureText;

use super::*;
use crate::diagram::Shown;

const FLOW: &str = "flowchart LR\n  A[Start] --> B[End]";
const OTHER: &str = "flowchart LR\n  C[Here] --> D[There]";
const LONGER: &str = "flowchart LR\n  A[Start] --> B[End] --> C[Later]";
const ROOMY: f32 = 100_000.;

fn roomed(cx: &mut TestAppContext, at: usize, width: f32) {
    cx.simulate_bounds(&format!("fence-{at}-room"), (0., 0.), (width, 400.));
    cx.run_until_parked();
}

fn opened_unroomed(blocks: Vec<Block>) -> (TestAppContext, Entity<Document>) {
    let mut cx = TestAppContext::new();
    cx.host().measure_text();
    let document = cx.open::<Document>();
    shown(&mut cx, &document, blocks);
    (cx, document)
}

fn opened(blocks: Vec<Block>) -> (TestAppContext, Entity<Document>) {
    let count = blocks.len();
    let (mut cx, document) = opened_unroomed(blocks);
    for at in 0..count {
        if stands(&cx, &format!("fence-{at}-room")) {
            roomed(&mut cx, at, ROOMY);
        }
    }
    (cx, document)
}

fn asked(cx: &TestAppContext) -> Vec<Vec<String>> {
    (cx.host().requests::<MeasureText>().iter())
        .map(|runs| runs.iter().map(|run| run.text.clone()).collect())
        .collect()
}

fn true_width(cx: &mut TestAppContext, document: &Entity<Document>) -> f32 {
    cx.update(document, |document, _, cx| {
        let theme = *cx.global::<view::Theme>();
        let fences = &document.fences;
        let block = fences.block("fence-0", cx);
        let shown = block
            .get()
            .diagram
            .stands(FLOW, &theme, &fences.labels().get());
        match shown {
            Some(Shown::Drawn(drawing)) => drawing.width,
            shown => panic!("not drawn: {shown:?}"),
        }
    })
}

fn drawn_width(cx: &TestAppContext) -> f32 {
    view::testing::drawn_px(cx.style("fence-0-drawing").size.width)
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
    cx.simulate_pinch("fence-0", pinch);
    cx.run_until_parked();
}

#[test]
fn every_diagram_draws_in_place_after_one_measure_of_its_labels() {
    let (cx, _) = opened(vec![read("mermaid", FLOW), read(" Mermaid", OTHER)]);
    for label in ["Start", "End", "Here", "There"] {
        assert!(cx.has_text(label), "{label}: {:?}", cx.texts());
    }
    assert!(!stands(&cx, "fence-0-code") && !stands(&cx, "fence-1-code"));
    assert_eq!(asked(&cx), [["End", "Here", "Start", "There"]]);
}

#[test]
fn a_diagram_says_it_is_one_and_where_how_its_words_join_is_read() {
    let (mut cx, _) = opened(vec![read("mermaid", FLOW)]);
    let drawing = cx.interactivity("fence-0-drawing");
    assert_eq!(drawing.role, Some(Role::Group));
    let said = drawing.aria.label.clone().expect("the drawing is named");
    assert!(said.contains("Show source"), "{said}");
    cx.simulate_focus("fence-0-switch");
    clicked(&mut cx, "fence-0-switch");
    assert!(stands(&cx, "fence-0-code"));
}

#[test]
fn a_block_in_another_language_stays_code_and_asks_nothing() {
    let (cx, _) = opened(vec![read("rust", FLOW)]);
    assert!(stands(&cx, "fence-0-code"));
    assert!(!stands(&cx, "fence-0-switch"));
    assert!(asked(&cx).is_empty());
}

#[test]
fn the_switch_shows_the_source_and_the_drawing_again() {
    let (mut cx, _) = opened(vec![read("mermaid", FLOW), read("mermaid", OTHER)]);
    clicked(&mut cx, "fence-0-switch");
    assert!(stands(&cx, "fence-0-code") && !stands(&cx, "fence-0"));
    assert!(stands(&cx, "fence-1"), "only the block switched");
    clicked(&mut cx, "fence-0-switch");
    assert!(cx.has_text("Start"), "its room is kept: {:?}", cx.texts());
    assert_eq!(asked(&cx).len(), 1, "the drawing was kept");
}

#[test]
fn a_source_it_cannot_read_shows_its_code_and_which_line_and_no_other_block_changes() {
    let broken = "stateDiagram-v2\n  대기 --> 진행\n  대기 -- 진행";
    let (cx, _) = opened(vec![read("mermaid", broken), read("mermaid", OTHER)]);
    assert!(stands(&cx, "fence-0-code") && stands(&cx, "fence-0-failed"));
    let texts = cx.texts();
    let named = texts.iter().any(|text| text.contains("line 3"));
    assert!(named, "the block says which line: {texts:?}");
    assert!(cx.has_text("There"), "the next diagram still draws");
}

#[test]
fn a_refused_measure_shows_each_source_and_why() {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.refuse::<MeasureText>("unknown_request", "a host before level 60");
    let document = cx.open::<Document>();
    let blocks = vec![read("mermaid", FLOW), read("mermaid", OTHER)];
    shown(&mut cx, &document, blocks);
    for at in 0..2 {
        assert!(stands(&cx, &format!("fence-{at}-code")));
        assert!(stands(&cx, &format!("fence-{at}-failed")));
    }
}

#[test]
fn a_block_being_edited_stays_code_and_only_its_new_labels_are_measured_after() {
    let (mut cx, document) = opened(vec![editable("mermaid", FLOW), read("mermaid", OTHER)]);
    let other = || read("mermaid", OTHER);
    shown(&mut cx, &document, vec![edited("mermaid", LONGER), other()]);
    assert!(stands(&cx, "fence-0-code") && !stands(&cx, "fence-0"));
    assert!(stands(&cx, "fence-1"), "only the edited block");
    assert_eq!(asked(&cx).len(), 1, "nothing is laid out while edited");
    shown(
        &mut cx,
        &document,
        vec![editable("mermaid", LONGER), other()],
    );
    assert!(cx.has_text("Later"), "{:?}", cx.texts());
    assert_eq!(asked(&cx)[1], ["Later"]);
}

#[test]
fn a_drawing_waits_for_the_room_layout_gives_it_and_then_fills_that_width() {
    let (mut cx, document) = opened_unroomed(vec![read("mermaid", FLOW)]);
    assert!(stands(&cx, "fence-0"));
    assert!(!cx.has_text("Start"), "nothing is drawn before layout");
    let width = true_width(&mut cx, &document);
    roomed(&mut cx, 0, width / 4.);
    assert!(cx.has_text("Start"), "{:?}", cx.texts());
    assert!(near(drawn_width(&cx), width / 4.), "{}", drawn_width(&cx));
    roomed(&mut cx, 0, width / 2.);
    assert!(near(drawn_width(&cx), width / 2.), "a wider room refits it");
}

#[test]
fn a_drawing_narrower_than_its_room_keeps_its_true_size_and_offers_no_zoom() {
    let (mut cx, document) = opened_unroomed(vec![read("mermaid", FLOW)]);
    let width = true_width(&mut cx, &document);
    roomed(&mut cx, 0, width * 2.);
    assert!(near(drawn_width(&cx), width));
    assert!(!stands(&cx, "fence-0-grow") && !stands(&cx, "fence-0-shrink"));
}

#[test]
fn a_new_room_that_leaves_the_scale_as_it_was_builds_nothing() {
    let (mut cx, document) = opened_unroomed(vec![read("mermaid", FLOW)]);
    let width = true_width(&mut cx, &document);
    roomed(&mut cx, 0, width * 2.);
    let renders = cx.renders();
    roomed(&mut cx, 0, width * 3.);
    assert_eq!(cx.renders(), renders);
    roomed(&mut cx, 0, width / 2.);
    assert!(cx.renders() > renders);
}

#[test]
fn the_buttons_zoom_between_the_rooms_width_and_the_true_size() {
    let (mut cx, document) = opened_unroomed(vec![read("mermaid", FLOW)]);
    let width = true_width(&mut cx, &document);
    roomed(&mut cx, 0, width / 4.);
    clicked(&mut cx, "fence-0-grow");
    let wide = drawn_width(&cx);
    assert!(near(wide, width / 2.), "wider than its room, it scrolls");
    clicked(&mut cx, "fence-0-grow");
    assert!(
        near(drawn_width(&cx), width),
        "no larger than its true size"
    );
    clicked(&mut cx, "fence-0-shrink");
    clicked(&mut cx, "fence-0-shrink");
    let fitted = drawn_width(&cx);
    assert!(near(fitted, width / 4.), "no smaller than its room");
    roomed(&mut cx, 0, width / 8.);
    let refitted = drawn_width(&cx);
    assert!(near(refitted, width / 8.), "it follows a narrower room");
}

#[test]
fn a_pinch_zooms_by_its_delta_within_the_same_ends() {
    let (mut cx, document) = opened_unroomed(vec![read("mermaid", FLOW)]);
    let width = true_width(&mut cx, &document);
    roomed(&mut cx, 0, width / 4.);
    pinched(&mut cx, 1.);
    assert!(near(drawn_width(&cx), width / 2.));
    pinched(&mut cx, 3.);
    assert!(near(drawn_width(&cx), width));
    pinched(&mut cx, -0.9);
    assert!(near(drawn_width(&cx), width / 4.));
}
