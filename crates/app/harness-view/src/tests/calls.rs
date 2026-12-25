//! The calls of an agent that made many: a page of them is drawn as far as a person came down it,
//! by a hand or by the keys, and twenty to forty further.
use super::interval_usage::sample;
use super::*;
use view::wire::Node;

const CALLS: u64 = 200;

fn calls_of_many() -> TestAppContext {
    let made = (1..=CALLS).map(|event| harness::UsageRecord {
        event,
        time: LAST_TIME + event,
        ..sample()
    });
    let net = Net {
        usage: made.collect(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    for press in ["agent-12", "agent-tab-calls"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    cx
}

fn row_of(event: u64) -> String {
    format!("usage-call-{event}")
}

fn drawn(cx: &TestAppContext) -> usize {
    let drawn = (1..=CALLS).filter(|event| cx.find(&row_of(*event)).is_some());
    drawn.count()
}

fn holder<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    let mut children = node.children().iter();
    match children.any(|child| child.key() == Some(key)) {
        true => Some(node),
        false => (node.children().iter()).find_map(|child| holder(child, key)),
    }
}

fn rows_over(cx: &TestAppContext, sensor: &str) -> Vec<String> {
    let holder = holder(cx.root(), sensor).expect("what the sensor lies behind");
    let rows = holder.children().iter().filter_map(Node::key);
    let rows = rows.filter(|key| *key != sensor);
    rows.map(str::to_owned).collect()
}

#[test]
fn a_page_of_many_calls_is_drawn_as_far_as_a_person_comes() {
    let mut cx = calls_of_many();
    assert_eq!(drawn(&cx), 40);
    for at in (20..=160).step_by(20) {
        let sensor = format!("usage-calls-to-{at}");
        let last = (at..at + 20).map(|at| format!("{}-row", row_of(CALLS - at)));
        assert_eq!(
            rows_over(&cx, &sensor),
            last.collect::<Vec<_>>(),
            "wherever among the last rows a scroll lands, it is heard"
        );
        cx.simulate_bounds(&sensor, (0., 600.), (700., 600.));
        assert_eq!(drawn(&cx) as u64, at + 40);
    }
    assert_eq!(drawn(&cx), 200);
    assert!(cx.find("usage-calls-to-180").is_none(), "no row is left");
}

fn is_met(cx: &TestAppContext, event: u64) -> bool {
    cx.interactivity(&row_of(event)).aria.active_descendant
}

#[test]
fn the_keys_go_to_the_last_of_many_calls_at_once() {
    let mut cx = calls_of_many();
    cx.simulate_focus("usage-calls-rows");
    assert!(is_met(&cx, CALLS));
    cx.simulate_key_down("usage-calls-rows", "ctrl-end");
    cx.run_until_parked();
    assert_eq!(drawn(&cx), 200);
    assert!(is_met(&cx, 1));
}
