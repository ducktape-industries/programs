use super::*;
use view::wire::Motion;

const FOLDS: &str = "pages-row-2-inside";
const PRESS: &str = "pages-toggle-2";
const LINES: [&str; 2] = ["pages-row-3-place", "pages-row-4-place"];

fn held() -> Tree {
    let title = pages::PageBlock {
        id: pages::TITLE,
        parent: None,
        pos: vec![1],
        kind: pages::Kind::Title,
        text: "Moving day".into(),
        marks: Vec::new(),
        checked: false,
        rev: 1,
        by: 15,
    };
    let toggle = pages::PageBlock {
        id: 2,
        pos: vec![2],
        kind: pages::Kind::Toggle { open: true },
        text: "What goes last".into(),
        ..title.clone()
    };
    let line = |id| pages::PageBlock {
        id,
        parent: Some(2),
        pos: vec![id as u8],
        kind: pages::Kind::Paragraph,
        text: format!("Box number {id}"),
        ..title.clone()
    };
    Tree::of(vec![title.clone(), toggle, line(3), line(4)])
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.never::<view::methods::Query<pages::Pages>>();
    host.never::<view::methods::Query<identity::Identity>>();
    host.never::<view::methods::Query<chat::Chat>>();
    host.never::<view::methods::Submit<pages::Pages>>();
    host.handle::<view::methods::HostRandom>(|len| Ok(vec![14; len as usize]));
    let pages = cx.open::<Pages>();
    cx.simulate_resize(1800., 1000.);
    cx.update(&pages, |view, _, cx| {
        view.me = Some(15);
        let mut doc = Doc::of(page(), Sync::of(1, 0, held()), 100);
        doc.by = view.me;
        view.doc = Some(doc);
        cx.notify();
    });
    cx.run_until_parked();
    cx
}

fn motion(cx: &TestAppContext, id: &str) -> Motion {
    cx.interactivity(id)
        .motion
        .as_deref()
        .cloned()
        .unwrap_or_default()
}

fn eases(cx: &TestAppContext) -> bool {
    motion(cx, FOLDS)
        .height
        .is_some_and(|height| height.duration_ms > 0)
}

#[test]
fn a_toggle_folds_as_it_is_pressed_and_its_lines_come_in_turn() {
    let mut cx = opened();
    assert!(!eases(&cx), "a page that opens with it open shows it so");
    assert!(LINES.iter().all(|line| motion(&cx, line).enter.is_none()));
    cx.simulate_click(PRESS);
    cx.run_until_parked();
    assert!(eases(&cx));
    assert!(cx.node(FOLDS).children().is_empty());
    cx.simulate_click(PRESS);
    cx.run_until_parked();
    assert!(eases(&cx));
    let waits = LINES.map(|line| {
        let enter = motion(&cx, line).enter.expect("a line comes in");
        assert!(enter.joining, "a list that scrolls to it shows it still");
        enter.timing.delay_ms
    });
    assert!(waits[0] < waits[1], "{waits:?}");
}

#[test]
fn what_is_written_after_stands_at_once() {
    let mut cx = opened();
    cx.simulate_click(PRESS);
    cx.simulate_click(PRESS);
    cx.run_until_parked();
    assert!(eases(&cx));
    cx.simulate_input(&crate::hand::field_id(3), "The kettle");
    cx.run_until_parked();
    assert!(!eases(&cx));
}
