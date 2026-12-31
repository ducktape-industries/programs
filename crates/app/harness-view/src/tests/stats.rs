//! The Stats page beside the agents: whose tokens are unfolded and what they went to, and what is
//! stopped, which it lists in every look.
use super::tokens::used;
use super::work::{by_work, in_order, working};
use super::*;
use view::Length;
use view::methods::LinkVisit;
use view::wire::Node;

fn stopped() -> Net {
    Net {
        failing: vec![failing::failing(7, 4)],
        ..Net::default()
    }
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

#[test]
fn what_is_stopped_is_listed_where_there_is_no_page_of_work() {
    let (mut cx, shared) = seated(stopped(), EDDY);
    in_order(&cx, &["1 stopped", "Scout · #general", "The one request"]);
    assert!(!cx.has_text("Work says why"), "{:?}", cx.texts());
    let aria = &cx.interactivity("stats-failing-7").aria;
    assert_eq!(aria.label.as_deref(), Some("Scout, #general"));
    let why = aria.description.as_deref().unwrap_or_default();
    assert!(why.contains("prompt is too long"), "{why}");
    press(&mut cx, "stats-failing-7");
    press(&mut cx, "conversation-usage");
    assert!(cx.find("thread-failing").is_some(), "{:?}", cx.texts());
    press(&mut cx, "used-back");
    press(&mut cx, "conversation-back");
    press(&mut cx, "agent-back");
    shared.borrow_mut().failing.clear();
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(cx.find("stats-failing-7").is_none());
    in_order(&cx, &["Nothing is stopped."]);
}

#[test]
fn the_work_look_also_opens_a_stop_directly_from_stats() {
    for touch in [false, true] {
        let (mut cx, _) = seated_wearing(stopped(), EDDY, by_work);
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
            cx.simulate_turn("agents-tab-stats");
        }
        in_order(&cx, &["1 stopped", "Scout · #general", "The one request"]);
        press(&mut cx, "stats-failing-7");
        opens_its_usage(&mut cx);
        assert!(cx.find("thread-failing").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn what_is_asked_again_by_itself_is_not_stopped() {
    let net = Net {
        wakes: vec![(7, harness::Wake::Retry { at: 9100 })],
        ..stopped()
    };
    let (cx, _) = seated(net, EDDY);
    assert!(!cx.has_text("1 stopped"), "{:?}", cx.texts());
    in_order(&cx, &["Nothing is stopped."]);
}

#[test]
fn an_agent_unfolds_what_its_tokens_went_to_and_each_opens_where_it_is() {
    let (mut cx, _) = seated(working(), EDDY);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    in_order(
        &cx,
        &[
            "Scout",
            "#general",
            "Send invoices on the first of the month",
        ],
    );
    let ledger = "stats-piece-ducktape-industries/task task 41";
    assert!(cx.find(ledger).is_none(), "one is open at a time");
    press(&mut cx, &format!("stats-agent-{ATLAS}"));
    assert!(!cx.has_text("#general"), "{:?}", cx.texts());
    in_order(&cx, &["Atlas", "Move the ledger to the new store"]);
    press(&mut cx, ledger);
    let link = ducklink::mint("garage#0a1b2c3d", ::task::PROGRAM, &["41"]);
    assert_eq!(cx.host().visited(LinkPlace::Beside), Vec::from_iter(link));
    press(&mut cx, &format!("stats-agent-{ATLAS}"));
    assert!(cx.find(ledger).is_none(), "{:?}", cx.texts());
}

#[test]
fn what_is_read_of_an_agent_stands_as_a_piece_of_it_so_the_rows_under_it_stay() {
    fn bar(node: &Node) -> &Node {
        node.children().first().map_or(node, bar)
    }
    fn words(node: &Node) -> Option<&Node> {
        let holds_words = node.children().iter().any(|child| child.text().is_some());
        match holds_words {
            true => Some(node),
            false => node.children().iter().find_map(words),
        }
    }
    let around = |cx: &TestAppContext, row: &str| {
        let room = cx.style(row).padding.clone();
        (room.top, room.bottom)
    };
    const READING: &str = "stats-pieces-loading";
    const LEDGER: &str = "stats-piece-ducktape-industries/task task 41";
    let (mut cx, net) = seated(working(), EDDY);
    net.borrow_mut().holds = Some(|query| matches!(query, harness::Query::UsageThreadHours { .. }));
    press(&mut cx, &format!("stats-agent-{ATLAS}"));
    let room = around(&cx, READING);
    let line = bar(cx.node(READING)).style().unwrap();
    let line = cx.styles()[line].size.height;
    net.borrow_mut().holds = None;
    cx.host().answer_held::<Query<harness::Harness>>();
    cx.run_until_parked();
    assert!(cx.find(READING).is_none(), "{:?}", cx.texts());
    assert_eq!(room, around(&cx, LEDGER));
    let title = words(cx.node(LEDGER)).and_then(Node::style).unwrap();
    let letters = cx.styles()[title].text.font_size;
    assert_eq!(line, letters.map(Length::from));
}

#[test]
fn an_agent_unfolds_from_a_fold_that_stood_closed() {
    let (mut cx, _) = seated(working(), EDDY);
    let atlas = format!("stats-agent-{ATLAS}");
    let held = |cx: &TestAppContext| {
        let row = cx.node(&format!("{atlas}-row"));
        let mut parts = row.children().iter();
        let fold = parts.find(|part| part.key() == Some("stats-unfolded"));
        fold.expect("the fold stands").children().len()
    };
    assert_eq!(held(&cx), 0, "{:?}", cx.texts());
    press(&mut cx, &atlas);
    assert_eq!(held(&cx), 1, "{:?}", cx.texts());
}

#[test]
fn an_agents_figures_open_its_metrics_on_the_same_range() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    in_order(
        &cx,
        &["Scout", "request", "tokens each", "from cache", "failed"],
    );
    press(&mut cx, "stats-range-week");
    press(&mut cx, "stats-figures");
    assert!(cx.find("agent-tab-metrics").is_some(), "{:?}", cx.texts());
    press(&mut cx, "agent-back");
    assert!(cx.find("stats-day-6").is_some(), "{:?}", cx.texts());
}

#[test]
fn back_from_an_agent_opened_in_stats_leads_to_stats() {
    for touch in [false, true] {
        let (mut cx, _) = seated_wearing(Net::default(), EDDY, by_work);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        if touch {
            cx.simulate_turn("agents-tab-stats");
        }
        press(&mut cx, "stats-figures");
        assert!(cx.find("stats").is_none(), "{:?}", cx.texts());
        match touch {
            true => cx.simulate_back(),
            false => {
                let back = format!("{:?}", cx.node("agent-back"));
                assert!(back.contains("Agents"), "{back}");
                cx.simulate_click("agent-back");
            }
        }
        cx.run_until_parked();
        assert!(cx.find("stats").is_some(), "{touch}: {:?}", cx.texts());
    }
}

#[test]
fn the_one_unfolded_stays_as_another_comes_to_use_more() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    assert!(cx.has_text("#general"), "{:?}", cx.texts());
    shared.borrow_mut().usage.push(used(ATLAS, 0, 5_000));
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    in_order(&cx, &["Atlas", "5.0k", "Scout", "#general"]);
}

#[test]
fn the_phone_root_has_agents_and_stats_tabs_and_no_model_budget() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(!cx.has_text("Model budget"), "{:?}", cx.texts());
    assert!(cx.has_text("My agents"));
    assert!(cx.find("stats").is_none());
    press(&mut cx, "agents-tab-stats");
    in_order(&cx, &["No price set", "117", "By agent", "Scout"]);
    press(&mut cx, "agents-tab-agents");
    assert!(cx.has_text("My agents"), "{:?}", cx.texts());
}
