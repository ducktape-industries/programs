use super::*;
use view::testing::TestAppContext;

const FLOW: &str = "flowchart LR\n  A[Start] --> B[End]";

fn framed(cx: &mut TestAppContext, source: &str) {
    cx.host().stream::<FrameGiven>().send(Framed {
        given: source.as_bytes().to_vec(),
        hears: true,
        flows: false,
    });
    cx.run_until_parked();
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host().handle::<MeasureText>(|runs| {
        Ok((runs.iter())
            .map(|run| TextSize {
                width: run.text.len() as f32 * run.size * 0.6,
                height: run.size * 1.6,
            })
            .collect())
    });
    cx.host().handle::<FrameTell>(|_| Ok(()));
    cx.open::<Mermaid>();
    cx.run_until_parked();
    cx
}

fn told(cx: &mut TestAppContext) -> Vec<Told> {
    (cx.host().requests::<FrameTell>().iter())
        .filter_map(|asking| frame::decode(&asking.kind, &asking.body))
        .collect()
}

#[test]
fn a_given_source_is_measured_once_then_drawn_and_its_size_told() {
    let mut cx = opened();
    framed(&mut cx, FLOW);
    let asked = cx.host().requests::<MeasureText>();
    assert_eq!(asked.len(), 1, "one ask for every label");
    let words: Vec<&str> = asked[0].iter().map(|run| run.text.as_str()).collect();
    assert_eq!(words, ["End", "Start"]);
    assert!(cx.has_text("Start"), "{:?}", cx.texts());
    assert!(cx.has_text("End"), "{:?}", cx.texts());
    let told = told(&mut cx);
    assert!(
        matches!(told.as_slice(), [Told::Drawn { width, height, .. }] if *width > 0. && *height > 0.),
        "{told:?}"
    );
}

#[test]
fn labels_measured_once_are_not_asked_again() {
    let mut cx = opened();
    framed(&mut cx, FLOW);
    framed(&mut cx, "flowchart LR\n  A[Start] --> B[End] --> C[Later]");
    let asked = cx.host().requests::<MeasureText>();
    let words: Vec<&str> = asked[1].iter().map(|run| run.text.as_str()).collect();
    assert_eq!(words, ["Later"]);
}

#[test]
fn a_source_it_cannot_read_is_told_failed_and_asks_nothing() {
    let mut cx = opened();
    framed(&mut cx, "not a diagram");
    assert!(cx.host().requests::<MeasureText>().is_empty());
    let told = told(&mut cx);
    assert!(matches!(told.as_slice(), [Told::Failed { .. }]), "{told:?}");
}

#[test]
fn a_refused_measure_is_told_failed() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<MeasureText>("unknown_request", "a host before level 60");
    cx.host().handle::<FrameTell>(|_| Ok(()));
    cx.open::<Mermaid>();
    framed(&mut cx, FLOW);
    let told = told(&mut cx);
    assert!(matches!(told.as_slice(), [Told::Failed { .. }]), "{told:?}");
    assert!(!cx.has_text("Start"), "{:?}", cx.texts());
}

#[test]
fn opened_in_a_pane_it_says_what_it_is_for() {
    let mut cx = opened();
    cx.host().stream::<FrameGiven>().send(Framed::default());
    cx.run_until_parked();
    assert!(cx.has_text(UNFRAMED), "{:?}", cx.texts());
    assert!(cx.host().requests::<MeasureText>().is_empty());
}
