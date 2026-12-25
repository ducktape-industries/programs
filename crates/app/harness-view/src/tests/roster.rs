//! What the agents cost the screens: the list one question for all of them and one of each, a page of
//! one agent nothing of the others however many there are, and the way back shows the list at once.
use super::work::{by_work, spent_in};
use super::*;

const HELPERS: u64 = 100;

fn helped_by(more: u64) -> Net {
    let mut net = Net::default();
    for number in HELPERS..HELPERS + more {
        let (name, conversation) = (format!("Helper {number}"), 10 * number);
        net.accounts.push(agent(number, &name, EDDY, true));
        net.setups
            .push(setup(number, &name, EDDY, Window::Tokens(200_000)));
        net.threads
            .push(thread(conversation, number, EDDY, "chat/general"));
        net.usage.push(spent_in(number, conversation));
    }
    net
}

fn on_a_phone(net: Net) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated(net, EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    (cx, shared)
}

fn harness_asked(cx: &TestAppContext) -> Vec<harness::Query> {
    cx.host().requests::<Query<harness::Harness>>()
}

fn asked_as_it_opens(cx: &mut TestAppContext, pressed: &str) -> Vec<harness::Query> {
    let before = harness_asked(cx).len();
    cx.simulate_click(pressed);
    cx.run_until_parked();
    harness_asked(cx).split_off(before)
}

fn whose_doing(asked: &[harness::Query]) -> Vec<u64> {
    let doing = asked.iter().filter_map(|one| match one {
        harness::Query::AgentNow { agent } => Some(*agent),
        _ => None,
    });
    doing.collect()
}

#[test]
fn the_list_asks_how_all_are_set_up_at_once_and_what_each_does_apart() {
    for more in [3, 40] {
        let (cx, _) = seated(helped_by(more), EDDY);
        let asked = harness_asked(&cx);
        let setups = |one: &&harness::Query| matches!(one, harness::Query::Setups { .. });
        assert_eq!(asked.iter().filter(setups).count(), 1, "{asked:?}");
        let every: Vec<u64> = [SCOUT, ATLAS]
            .into_iter()
            .chain(HELPERS..HELPERS + more)
            .collect();
        assert_eq!(whose_doing(&asked), every);
        let of_one = |one: &&harness::Query| {
            matches!(
                one,
                harness::Query::Agent { .. }
                    | harness::Query::Card { .. }
                    | harness::Query::Conversing { .. }
                    | harness::Query::ConversationsOpened { .. }
                    | harness::Query::UnderWayOf { .. }
            )
        };
        assert_eq!(asked.iter().filter(of_one).count(), 0, "{asked:?}");
    }
}

#[test]
fn a_page_of_one_agent_asks_and_hears_as_much_among_forty_as_among_three() {
    let costs = |more: u64| {
        let (mut cx, shared) = on_a_phone(helped_by(more));
        let page = asked_as_it_opens(&mut cx, "agent-12");
        asked_as_it_opens(&mut cx, "agent-tab-conversations");
        let conversation = asked_as_it_opens(&mut cx, "thread-7");
        for asked in [&page, &conversation] {
            assert!(whose_doing(asked).is_empty(), "it stood: {asked:?}");
        }
        let theirs = thread(9_000, HELPERS, EDDY, "chat/general");
        shared.borrow_mut().threads.push(theirs);
        let sent = cx.host().stand::<harness::Harness>().moved();
        assert!(sent.is_empty(), "{sent:?}");
        [page.len(), conversation.len()]
    };
    assert_eq!(costs(3), costs(40));
}

#[test]
fn a_link_to_one_agents_page_reads_the_day_of_that_agent_alone() {
    let (mut cx, _) = seated_before_any_head(helped_by(3), EDDY, by_work);
    let route = SCOUT.to_string();
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    let asked = harness_asked(&cx).into_iter();
    let days = asked.filter_map(|one| match one {
        harness::Query::UsageThreadHours { agent, .. } => Some(agent),
        _ => None,
    });
    let days: std::collections::BTreeSet<u64> = days.collect();
    let of_scout = std::collections::BTreeSet::from([SCOUT]);
    assert_eq!(days, of_scout, "{:?}", cx.texts());
}

#[test]
fn back_at_the_list_it_stands_as_it_was_while_each_agent_is_asked_again() {
    let (mut cx, _) = on_a_phone(helped_by(2));
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    let before = harness_asked(&cx).len();
    cx.host().never::<Query<harness::Harness>>();
    cx.simulate_back();
    cx.run_until_parked();
    let asked = harness_asked(&cx).split_off(before);
    let the_others = [ATLAS, HELPERS, HELPERS + 1];
    assert_eq!(whose_doing(&asked), the_others);
    for agent in [SCOUT].into_iter().chain(the_others) {
        let row = cx.find(&format!("agent-{agent}"));
        assert!(row.is_some(), "{agent}: {:?}", cx.texts());
    }
}
