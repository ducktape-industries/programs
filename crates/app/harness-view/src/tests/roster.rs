//! What the agents cost the screens: the list one question for all of them and one of each, a page of
//! one agent nothing of the others however many there are, and the way back shows the list at once.
//! In a window the list stands whole beside whatever is opened.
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

pub(super) fn on_a_phone(net: Net) -> (TestAppContext, Shared) {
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

fn opened_by_a_link(net: Net, dress: fn(&mut Agents), route: &str) -> TestAppContext {
    let (mut cx, _) = seated_before_any_head(net, EDDY, dress);
    cx.host().stream::<HostRoute>().send(route.to_owned());
    cx.run_until_parked();
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    cx
}

fn lists(cx: &TestAppContext, every: &[u64]) {
    for agent in every {
        let row = cx.find(&format!("agent-{agent}"));
        assert!(row.is_some(), "{agent}: {:?}", cx.texts());
    }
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
fn what_each_agent_does_is_asked_while_their_names_are_still_to_come() {
    let open = |cx: &mut TestAppContext| {
        cx.host().never::<Query<Identity>>();
        cx.open::<Agents>();
    };
    let (cx, _) = seated_in(TestAppContext::new(), helped_by(1), EDDY, open);
    let asked = harness_asked(&cx);
    assert_eq!(whose_doing(&asked), [SCOUT, ATLAS, HELPERS]);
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
    let cx = opened_by_a_link(helped_by(3), by_work, &SCOUT.to_string());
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
fn a_direct_link_to_an_account_without_a_record_asks_for_neither_the_day_nor_the_calls() {
    for dress in [by_work, work::by_asks] {
        let cx = opened_by_a_link(Net::default(), dress, &format!("{PAGER}/calls/24h"));
        assert!(cx.find("external-key").is_some(), "{:?}", cx.texts());
        for asked in harness_asked(&cx) {
            let reads_record = match &asked {
                harness::Query::UsageSums { sums, .. } => sums.iter().any(|sum| sum.agent == PAGER),
                harness::Query::UsageCalls { agent: PAGER, .. }
                | harness::Query::UsageStats { agent: PAGER, .. }
                | harness::Query::UsageNames { agent: PAGER, .. }
                | harness::Query::UsageThreadHours { agent: PAGER, .. }
                | harness::Query::AgentNow { agent: PAGER }
                | harness::Query::SessionNumbers { agent: PAGER, .. }
                | harness::Query::ToolKinds { agent: PAGER } => true,
                _ => false,
            };
            assert!(!reads_record, "{asked:?}");
        }
    }
}

#[test]
fn the_tab_in_a_link_stands_while_the_agent_is_being_read() {
    let (mut cx, _) = seated_in(TestAppContext::new(), Net::default(), EDDY, |cx| {
        cx.open::<Agents>();
        cx.host()
            .stream::<HostRoute>()
            .send(format!("{SCOUT}/calls/24h"));
    });
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(
        cx.has_text("Every call in the last 24 hours, newest first"),
        "{:?}",
        cx.texts()
    );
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
    lists(&cx, &[SCOUT]);
    lists(&cx, &the_others);
}

#[test]
fn in_a_window_every_agent_stands_beside_a_conversation_however_it_was_opened() {
    let route = format!("{SCOUT}/~7");
    let mut linked = opened_by_a_link(helped_by(2), |_| {}, &route);
    let (mut pressed, _) = seated(helped_by(2), EDDY);
    opens_the_conversation(&mut pressed);
    for cx in [&mut linked, &mut pressed] {
        cx.simulate_resize(1280., 800.);
        cx.run_until_parked();
        for tab in ["conversation-tab-progress", "conversation-tab-record"] {
            presses(cx, &[tab]);
            lists(cx, &[SCOUT, ATLAS, HELPERS, HELPERS + 1]);
        }
        opens_its_usage(cx);
        lists(cx, &[SCOUT, ATLAS, HELPERS, HELPERS + 1]);
    }
}

#[test]
fn in_a_window_a_conversation_opened_from_its_agent_asks_no_agent_again() {
    let (mut cx, _) = seated(helped_by(2), EDDY);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    let asked = asked_as_it_opens(&mut cx, "thread-7");
    let setups = |one: &&harness::Query| matches!(one, harness::Query::Setups { .. });
    assert_eq!(asked.iter().filter(setups).count(), 0, "{asked:?}");
    assert!(whose_doing(&asked).is_empty(), "{asked:?}");
}
