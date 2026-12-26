//! What a conversation's agent waits for, the work its calls started that goes on: on the page of what
//! it uses, under what its turn waits on, in a window and on a phone, and on the agent's row, read
//! again when it changes.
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
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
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
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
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

#[test]
fn a_change_that_is_called_otherwise_draws_the_row_that_waits_for_it_and_not_the_view() {
    let (mut cx, shared) = seated(working_on(vec![goes_on(1, 7, SCOUT, 12)]), EDDY);
    let forge = cx.host().stand::<forge::Forge>();
    cx.drawn_until_parked();
    shared.borrow_mut().changes_stand = "merged";
    forge.moved();
    let drawn = cx.drawn_until_parked();
    let row = "waits on payments #12 · Refund once · merged";
    let says = |text: &String| text.ends_with(row);
    assert!(cx.texts().iter().any(says), "{:?}", cx.texts());
    assert!(drawn.contains(&format!("agent-{SCOUT}")), "{drawn:?}");
    assert!(!drawn.contains(TestAppContext::THE_VIEW), "{drawn:?}");
}
