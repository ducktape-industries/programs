use super::*;
use crate::page_lines::Line;
use view::Entity;

fn todos_of(ids: std::ops::Range<u64>) -> Tree {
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
    let todo = |id| pages::PageBlock {
        id,
        pos: vec![id as u8],
        kind: pages::Kind::Todo { indent: 0 },
        text: format!("Box number {id}"),
        ..title.clone()
    };
    let todos: Vec<_> = ids.map(todo).collect();
    Tree::of(std::iter::once(title.clone()).chain(todos).collect())
}

const HIGH: f32 = 40.;

fn listed(ids: std::ops::Range<u64>) -> (TestAppContext, Entity<Pages>) {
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
        let mut doc = Doc::of(page(), Sync::of(1, 0, todos_of(ids)), 100);
        doc.by = view.me;
        view.doc = Some(doc);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_range("pages-rows", 0..5);
    cx.run_until_parked();
    (cx, pages)
}

fn lines(cx: &TestAppContext) -> &[Node] {
    cx.node("pages-rows").children()
}

fn column(line: &Node) -> &Node {
    let mut parts = line.children().iter();
    let column = parts.find(|part| part.key() == Some("pages-column"));
    column.expect("each line stands in the column")
}

fn order(cx: &TestAppContext) -> Vec<&str> {
    let shown = lines(cx).iter().take(5);
    shown.filter_map(Node::key).collect()
}

fn drawn(cx: &mut TestAppContext) {
    let asked = |node: &Node, under: &str| {
        let mut asked = None;
        fn walk(node: &Node, found: &mut impl FnMut(&Node)) {
            found(node);
            node.children().iter().for_each(|child| walk(child, found));
        }
        walk(node, &mut |node| {
            let key = node.key().filter(|key| key.starts_with(under));
            if let Some(key) = key.filter(|key| key.contains("-told-")) {
                asked = Some(key.to_owned());
            }
        });
        asked
    };
    let shown = lines(cx).iter().take(5).enumerate();
    let of_lines: Vec<_> = shown
        .filter_map(|(at, line)| Some((asked(line, "pages-line-")?, HIGH * at as f32)))
        .collect();
    let of_the_paper = asked(cx.root(), "pages-paper-");
    for (name, top) in of_lines {
        cx.simulate_bounds(&name, (0., top), (700., HIGH));
    }
    if let Some(name) = of_the_paper {
        cx.simulate_bounds(&name, (0., 0.), (1800., HIGH * 5.));
    }
    cx.run_until_parked();
}

fn is_set_back(cx: &TestAppContext, below: [Option<f32>; 5]) -> bool {
    let top = |line: &Node| {
        let column = column(line).style().expect("the column is styled");
        cx.styles()[column].inset.top
    };
    let below = below.map(|below| below.map(|below| px(below).into()));
    lines(cx).iter().map(top).take(5).eq(below)
}

fn slides(cx: &TestAppContext) -> bool {
    let slides = |line: &Node| {
        let place = column(line).children()[0].interactivity();
        let motion = place.and_then(|place| place.motion.as_ref());
        motion.is_some_and(|motion| motion.moves.is_some())
    };
    lines(cx).iter().any(slides)
}

fn holds(node: &Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

fn struck(cx: &TestAppContext) -> Vec<u64> {
    let shown = |id: &u64| cx.find(&format!("pages-row-{id}-strikes")).is_some();
    (5..8).filter(shown).collect()
}

#[test]
fn a_press_on_a_todos_box_strikes_it_and_sinks_it_and_another_takes_both_back() {
    let (mut cx, pages) = listed(5..8);
    let lines = |[first, second, third]: [u64; 3]| {
        let todos = [pages::TITLE, first, second, third].map(Line::Block);
        let lines = todos.into_iter().chain([Line::End]);
        lines.map(Line::key).collect::<Vec<_>>()
    };
    let stood = lines([5, 6, 7]);
    assert_eq!(order(&cx), stood);
    assert!(struck(&cx).is_empty());
    cx.simulate_click("pages-check-5");
    cx.run_until_parked();
    assert_eq!(order(&cx), stood, "the app has not told how high it is");
    let felt = [view::methods::Haptic::Done];
    assert_eq!(cx.host().requests::<view::methods::HostHaptic>(), felt);
    assert_eq!(struck(&cx), [5]);
    drawn(&mut cx);
    let sunk = lines([6, 7, 5]);
    assert_eq!(order(&cx), sunk);
    let back = [None, Some(40.), Some(40.), Some(-80.), None];
    assert!(is_set_back(&cx, back));
    assert!(!slides(&cx));
    drawn(&mut cx);
    assert!(is_set_back(&cx, [None; 5]));
    assert!(slides(&cx));
    drawn(&mut cx);
    drawn(&mut cx);
    assert!(!slides(&cx), "a pane pulled narrower plays no slide");
    assert_eq!(struck(&cx), [5]);
    cx.simulate_click("pages-check-5");
    cx.run_until_parked();
    drawn(&mut cx);
    assert_eq!(order(&cx), stood);
    assert!(struck(&cx).is_empty());
    let done = cx.update(&pages, |view, _, _| {
        let rows = &view.doc.as_ref().expect("the page").rows;
        rows.iter().any(|row| row.block.checked)
    });
    assert!(!done);
}

#[test]
fn a_todo_that_sinks_out_of_view_leaves_with_its_words_and_its_box_until_a_scroll() {
    let (mut cx, _pages) = listed(5..100);
    cx.simulate_click("pages-check-5");
    cx.run_until_parked();
    drawn(&mut cx);
    let leaves = cx.node("pages-row-5-leaves");
    let enter = leaves
        .interactivity()
        .and_then(|leaves| leaves.motion.as_ref()?.enter.as_ref());
    let from = enter.expect("it comes from where it stood").pose.translate;
    assert_eq!(from, Some([0., -160.]));
    assert!(holds(leaves, "pages-check-5") && holds(leaves, "pages-row-5-strikes"));
    assert!(
        !holds(leaves, &crate::hand::field_id(5)),
        "one field holds its words"
    );
    assert_eq!(order(&cx)[1], "pages-line-6");
    cx.simulate_range("pages-rows", 3..8);
    cx.run_until_parked();
    assert!(cx.find("pages-row-5-leaves").is_none());
    assert!(struck(&cx).is_empty());
    assert!(is_set_back(&cx, [None; 5]));
}

#[test]
fn a_box_ticked_by_hand_leaves_the_keys_in_the_words_and_one_come_to_by_keys_keeps_them() {
    let (mut cx, _pages) = listed(5..8);
    let holds_the_keys = |cx: &TestAppContext, id: &str| {
        assert_eq!(cx.focused().and_then(Node::key), Some(id));
    };
    let words = crate::hand::field_id(5);
    for ticked in [5, 6] {
        cx.simulate_focus(&words);
        cx.run_until_parked();
        cx.simulate_press(&format!("pages-check-{ticked}"));
        cx.run_until_parked();
        assert!(struck(&cx).contains(&ticked));
        holds_the_keys(&cx, &words);
    }
    cx.simulate_focus("pages-check-7");
    cx.run_until_parked();
    for is_ticked in [true, false] {
        cx.simulate_enter("pages-check-7");
        cx.run_until_parked();
        assert_eq!(struck(&cx).contains(&7), is_ticked);
        holds_the_keys(&cx, "pages-check-7");
    }
}
