//! What a conversation's agent waits for, the work its calls started that goes on: on the strip under
//! what its turn waits on, desktop and phone, and on the agent's row, read again when it changes.
use super::work::goes_on;
use super::*;

const WAITS: &str = "Waits on payments #12 · Refund once · open";

fn working_on(under_way: Vec<harness::UnderWay>) -> Net {
    Net {
        under_way,
        ..Net::default()
    }
}

#[test]
fn a_conversation_says_what_its_agent_waits_for_and_reads_it_again_when_it_changes() {
    let (mut cx, shared) = seated(working_on(vec![goes_on(1, 7, SCOUT, 12)]), EDDY);
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(WAITS), "{:?}", cx.texts());
    let mut nameless = goes_on(2, 7, SCOUT, 13);
    nameless.about = None;
    shared.borrow_mut().under_way.push(nameless);
    let changes = cx.host().stand::<harness::Harness>();
    changes.moved();
    cx.run_until_parked();
    let both = format!("{WAITS} · on forge");
    assert!(cx.has_text(&both), "{:?}", cx.texts());
    shared.borrow_mut().under_way.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(cx.find("thread-under-way").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_says_what_its_agent_waits_for() {
    let (mut cx, _) = seated(working_on(vec![goes_on(1, 7, SCOUT, 12)]), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    for key in [
        "agent-12",
        "agent-tab-conversations",
        "thread-7",
        "thread-details",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(WAITS), "{:?}", cx.texts());
    assert!(cx.find("thread-under-way").is_some());
}

#[test]
fn an_agents_row_says_the_newest_it_waits_for_and_counts_the_rest() {
    let (mut cx, shared) = seated(working_on(vec![goes_on(1, 7, SCOUT, 12)]), EDDY);
    let working = format!("in #general · waiting for the model {}", since());
    let row = format!("{working} · waits on payments #12 · Refund once · open");
    assert!(cx.has_text(&row), "{row}: {:?}", cx.texts());
    let next = goes_on(2, 7, SCOUT, 13);
    shared.borrow_mut().under_way.push(next);
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    let both = format!("{working} · waits on payments #13 · Refund once · open · 1 more wait");
    assert!(cx.has_text(&both), "{both}: {:?}", cx.texts());
}
