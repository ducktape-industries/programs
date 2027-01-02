//! What a block costs the open page: it is sent the answers the block moved and no other, it asks
//! for what joined alone, and it then shows what reading the page whole shows.
use super::*;

const HOUR: u64 = 3_600_000;

fn page_of_scout(net: Net, tab: &str) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click(&format!("agent-tab-{tab}"));
    cx.run_until_parked();
    (cx, shared)
}

fn harness_asked(cx: &TestAppContext) -> Vec<harness::Query> {
    cx.host().requests::<Query<harness::Harness>>()
}

fn block(cx: &mut TestAppContext) -> (Vec<harness::Query>, Vec<harness::Query>) {
    let before = harness_asked(cx).len();
    let sent = cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    (sent, harness_asked(cx).split_off(before))
}

fn named(conversation: u64) -> harness::Query {
    harness::Query::SessionRows {
        of: harness::SessionsOf::Named {
            conversations: vec![conversation],
        },
        page: harness::PageRequest::first(1),
    }
}

fn now_of_the(agent: u64) -> harness::Query {
    harness::Query::AgentNow { agent }
}

#[test]
fn a_turn_sends_its_conversation_alone() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    (shared.borrow_mut().topics).push((7, "Payments are slow".into()));
    let (sent, asked) = block(&mut cx);
    let its_rows = [named(7), now_of_the(SCOUT)];
    let of_it = |one: &harness::Query| {
        matches!(one, harness::Query::AtWork { .. }) || its_rows.contains(one)
    };
    assert!(!sent.is_empty() && sent.iter().all(of_it), "{sent:?}");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(cx.has_text("Payments are slow"), "{:?}", cx.texts());

    (shared.borrow_mut().topics).push((9, "Paged at night".into()));
    let (sent, asked) = block(&mut cx);
    assert_eq!(sent, [now_of_the(ATLAS)], "for its row in the list");
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn a_conversation_that_opens_or_closes_moves_the_list_and_only_the_one_that_opened_is_asked() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    assert!(cx.find("thread-7").is_some(), "{:?}", cx.texts());
    shared.borrow_mut().threads[0].closed = true;
    let (_, asked) = block(&mut cx);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(cx.find("thread-7").is_none(), "{:?}", cx.texts());
    let opened = thread(11, SCOUT, EDDY, "chat/deploys");
    shared.borrow_mut().threads.push(opened);
    let (_, asked) = block(&mut cx);
    let what_it_is_about = |one: &harness::Query| match one {
        harness::Query::LinksOf { conversations, .. } => conversations == &[11],
        _ => false,
    };
    let of_it = |one: &harness::Query| *one == named(11) || what_it_is_about(one);
    assert!(asked.iter().all(of_it), "{asked:?}");
    assert!(cx.find("thread-11").is_some(), "{:?}", cx.texts());
    let theirs = thread(13, ATLAS, EDDY, "chat/deploys");
    shared.borrow_mut().threads.push(theirs);
    let (sent, asked) = block(&mut cx);
    assert_eq!(sent, [now_of_the(ATLAS)]);
    assert!(asked.is_empty(), "{asked:?}");
}

fn listed_now(cx: &TestAppContext) -> Vec<u64> {
    let texts = cx.texts();
    let rows = texts
        .iter()
        .filter_map(|text| text.strip_prefix("#general · "));
    rows.filter_map(|number| number.parse().ok()).collect()
}

#[test]
fn the_conversations_more_shows_are_followed_as_the_first_ones_are() {
    let mut net = Net::default();
    let opened = (100..140).map(|id| thread(id, SCOUT, EDDY, "chat/general"));
    net.threads.extend(opened);
    let (mut cx, shared) = page_of_scout(net, "conversations");
    let of = |cx: &TestAppContext| cx.interactivity("thread-139").aria.size_of_set;
    assert_eq!(listed_now(&cx), (120..140).rev().collect::<Vec<u64>>());
    assert_eq!(of(&cx), None, "how many there are is not read yet");
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    assert_eq!(listed_now(&cx), (100..140).rev().collect::<Vec<u64>>());
    let opened = thread(200, SCOUT, EDDY, "chat/general");
    shared.borrow_mut().threads.push(opened);
    block(&mut cx);
    let mut newest = vec![200];
    newest.extend((101..140).rev());
    assert_eq!(listed_now(&cx), newest);
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    assert_eq!(listed_now(&cx).len(), 42, "{:?}", cx.texts());
    assert!(cx.find("agent-sessions-more").is_none());
    assert!(of(&cx).is_some());
}

#[test]
fn a_final_error_shows_on_every_screen_until_it_is_gone() {
    let at_rest = || {
        let mut net = Net::default();
        net.threads[0].asking = Asking::Idle;
        net
    };
    let home = seated(at_rest(), EDDY);
    let agent = page_of_scout(at_rest(), "conversations");
    let mut open = page_of_scout(at_rest(), "conversations");
    presses(&mut open.0, &["thread-7", "conversation-usage"]);
    type Tells = fn(&TestAppContext) -> bool;
    let screens: [(_, &str, Tells); 3] = [
        (home, "home", |cx| cx.find("stats-failing-7").is_some()),
        (agent, "its agent", |cx| {
            written(cx, "thread-7-state") == ["Failing"]
        }),
        (open, "its page", |cx| cx.find("thread-failing").is_some()),
    ];
    for ((mut cx, shared), screen, tells) in screens {
        for failing in [vec![super::failing::failing(7, 1)], Vec::new()] {
            let stands = !failing.is_empty();
            shared.borrow_mut().failing = failing;
            block(&mut cx);
            assert_eq!(tells(&cx), stands, "{screen}: {:?}", cx.texts());
        }
    }
}

const RELAY: u64 = 40;

fn two_with_no_file_to_read() -> Net {
    let mut net = Net::default();
    let atlas = net.setups.iter_mut().find(|setup| setup.agent == ATLAS);
    let atlas = atlas.expect("the net holds Atlas");
    atlas.configured = Configured::External;
    atlas.path = String::new();
    net.accounts.push(agent(RELAY, "Relay", EDDY, true));
    net.setups.push(AgentSetup {
        path: "relay.md".into(),
        configured: Configured::Unreadable {
            reason: "invalid_input: \"relay.md\" is not absolute: a path starts with /".into(),
        },
        ..setup(RELAY, "Relay", EDDY, Window::Tokens(200_000))
    });
    net
}

#[test]
fn an_agent_whose_file_is_refused_holds_back_no_other_card() {
    let (mut cx, shared) = seated(two_with_no_file_to_read(), EDDY);
    shared.borrow_mut().threads[0].closed = true;
    block(&mut cx);
    assert!(cx.has_text("last in #general"), "{:?}", cx.texts());
    let files = cx.host().requests::<Query<files_trait::Asked>>();
    let asks_of_a_file =
        |query: &files_trait::Query| matches!(query, files_trait::Query::Stat { .. });
    assert!(!files.iter().any(asks_of_a_file), "{files:?}");
}

#[test]
fn an_account_model_lost_moves_the_agents_state_and_nothing_else() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    assert!(!cx.has_text("Can't answer"), "{:?}", cx.texts());
    let before = harness_asked(&cx).len();
    shared.borrow_mut().serving.clear();
    let sent = cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    let of_serving = |one: &harness::Query| matches!(one, harness::Query::Serving { .. });
    assert!(!sent.is_empty() && sent.iter().all(of_serving), "{sent:?}");
    assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
    let asked = harness_asked(&cx).split_off(before);
    let of_what_is_at_work = harness::ServingOf::Conversation(7);
    let whether_it_goes_on = harness::Query::Serving {
        of: of_what_is_at_work,
    };
    assert_eq!(asked, [whether_it_goes_on]);
}

#[test]
fn a_configuration_that_moved_sends_its_agents_setup_and_no_conversation() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    let at = (shared.borrow().setups.iter())
        .position(|setup| setup.agent == SCOUT)
        .unwrap();
    if let Configured::Provided { config, .. } = &mut shared.borrow_mut().setups[at].configured {
        config.model = "another-model".into();
    }
    let (sent, asked) = block(&mut cx);
    let of_setups = |one: &harness::Query| {
        matches!(
            one,
            harness::Query::Setups { .. } | harness::Query::Agent { agent: SCOUT }
        )
    };
    assert!(!sent.is_empty() && sent.iter().all(of_setups), "{sent:?}");
    assert!(asked.is_empty(), "{asked:?}");
}

fn record(event: u64, time: u64, kind: harness::UsageKind) -> harness::UsageRecord {
    harness::UsageRecord {
        event,
        time,
        started: Some(time - 40),
        finished: Some(time),
        kind,
        ..interval_usage::sample()
    }
}

fn tool(name: &str, failed: Option<bool>) -> harness::UsageKind {
    harness::UsageKind::Tool {
        id: format!("call-{name}"),
        name: name.into(),
        failed,
    }
}

fn model(name: &str, input: u64) -> harness::UsageKind {
    harness::UsageKind::Model {
        model: name.into(),
        usage: Usage {
            input,
            ..Usage::default()
        },
        tools: Vec::new(),
    }
}

fn running(event: u64, time: u64) -> harness::UsageRecord {
    harness::UsageRecord {
        finished: None,
        frame: None,
        ..record(event, time, tool("pod_exec", None))
    }
}

fn failed(running: &harness::UsageRecord) -> harness::UsageRecord {
    harness::UsageRecord {
        finished: Some(running.time + 500),
        frame: Some(4),
        kind: tool("pod_exec", Some(true)),
        ..running.clone()
    }
}

fn spent(records: Vec<harness::UsageRecord>) -> Net {
    Net {
        usage: records,
        ..Net::default()
    }
}

fn shows_what_a_page_opened_now_shows(cx: &TestAppContext, shared: &Shared, tab: &str) {
    let (opened, _) = page_of_scout(spent(shared.borrow().usage.clone()), tab);
    assert_eq!(cx.texts(), opened.texts());
}

#[test]
fn a_call_sends_the_sums_it_adds_to_and_the_page_shows_what_a_whole_read_does() {
    let ran = running(2, LAST_TIME - 2 * HOUR);
    let records = vec![interval_usage::sample(), ran.clone()];
    let (mut cx, shared) = page_of_scout(spent(records), "metrics");

    let answer = record(3, LAST_TIME + 1_000, model("another-model", 5_000));
    shared.borrow_mut().usage.push(answer);
    let (sent, asked) = block(&mut cx);
    let small = |one: &harness::Query| match one {
        harness::Query::UsageStats { step, .. } => step.is_some(),
        harness::Query::UsageNames { .. } => true,
        harness::Query::UsageSums { sums, .. } => sums.len() == 1,
        _ => false,
    };
    assert!(!sent.is_empty() && sent.iter().all(small), "{sent:?}");
    let [harness::Query::UsageSums { sums, .. }] = &asked[..] else {
        panic!("the name used first now is summed alone: {asked:?}")
    };
    let first_used = harness::UsageFacet::Model {
        model: "another-model".into(),
        summary: false,
    };
    assert_eq!(sums[0].facet, first_used);
    assert!(cx.has_text("another-model"), "{:?}", cx.texts());
    assert!(cx.has_text("5,117"), "{:?}", cx.texts());
    shows_what_a_page_opened_now_shows(&cx, &shared, "metrics");

    shared.borrow_mut().usage[1] = failed(&ran);
    block(&mut cx);
    shows_what_a_page_opened_now_shows(&cx, &shared, "metrics");
}

#[test]
fn behind_another_tab_a_call_sends_its_count_alone_and_metrics_opened_again_shows_it() {
    let records = vec![interval_usage::sample()];
    let (mut cx, shared) = page_of_scout(spent(records), "metrics");
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(cx.has_text("Calls · 1"), "{:?}", cx.texts());
    let answer = record(3, LAST_TIME + 1_000, model("another-model", 5_000));
    shared.borrow_mut().usage.push(answer);
    let (sent, asked) = block(&mut cx);
    let count = |one: &harness::Query| match one {
        harness::Query::UsageSums { sums, .. } => sums
            .iter()
            .all(|sum| sum.facet == harness::UsageFacet::Whole),
        _ => false,
    };
    assert!(!sent.is_empty() && sent.iter().all(count), "{sent:?}");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(cx.has_text("Calls · 2"), "{:?}", cx.texts());
    cx.simulate_click("agent-tab-metrics");
    cx.run_until_parked();
    shows_what_a_page_opened_now_shows(&cx, &shared, "metrics");
}

#[test]
fn a_name_past_the_first_rows_takes_its_place_with_all_it_spent_once_it_is_used_now() {
    let past = |at: u64| {
        let kind = model(&format!("model-{at}"), 1_000 - 10 * at);
        record(at, LAST_TIME - 3 * HOUR, kind)
    };
    let (mut cx, shared) = page_of_scout(spent((10..22).map(past).collect()), "metrics");
    assert!(cx.has_text("model-10"), "{:?}", cx.texts());
    assert!(!cx.has_text("model-21"), "{:?}", cx.texts());
    assert!(cx.find("usage-models-more").is_some());
    let now = record(30, LAST_TIME + 1_000, model("model-21", 5_000));
    shared.borrow_mut().usage.push(now);
    block(&mut cx);
    let texts = cx.texts();
    let ranks = |name: &str| texts.iter().position(|text| text == name);
    assert!(ranks("model-21") < ranks("model-10"), "{texts:?}");
    let first = ranks("model-21").expect("the most spent by both ranks first");
    assert_eq!(
        texts[first + 1],
        "2",
        "its responses then and now: {texts:?}"
    );
    assert_eq!(ranks("model-19"), None, "{texts:?}");
    shows_what_a_page_opened_now_shows(&cx, &shared, "metrics");
}

#[test]
fn a_call_of_another_agent_sends_nothing() {
    let (mut cx, shared) = page_of_scout(Net::default(), "metrics");
    let theirs = harness::UsageRecord {
        agent: ATLAS,
        ..record(2, LAST_TIME, model("m", 1))
    };
    shared.borrow_mut().usage.push(theirs);
    let (sent, asked) = block(&mut cx);
    assert!(sent.is_empty() && asked.is_empty(), "{sent:?} {asked:?}");
}

#[test]
fn a_call_joins_the_newest_ones_and_one_that_ends_is_shown_ended() {
    let (mut cx, shared) = page_of_scout(Net::default(), "calls");
    let ran = running(3, LAST_TIME + 1_000);
    shared.borrow_mut().usage.push(ran.clone());
    block(&mut cx);
    assert!(cx.find("usage-call-3").is_some(), "{:?}", cx.texts());
    assert!(cx.find("usage-call-1").is_some(), "{:?}", cx.texts());

    let answer = record(4, LAST_TIME + 2_000, model("another-model", 5_000));
    shared.borrow_mut().usage.push(answer);
    let (_, asked) = block(&mut cx);
    let calls = (asked.iter()).filter_map(|one| match one {
        harness::Query::UsageCalls { from, .. } => Some(*from),
        _ => None,
    });
    let since = calls.collect::<Vec<_>>();
    assert_eq!(
        since,
        [ran.time],
        "from the newest call shown, not the page"
    );
    shows_what_a_page_opened_now_shows(&cx, &shared, "calls");

    shared.borrow_mut().usage[1] = failed(&ran);
    block(&mut cx);
    shows_what_a_page_opened_now_shows(&cx, &shared, "calls");
    let (_, asked) = block(&mut cx);
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn the_calls_behind_a_reason_gain_the_one_that_fails_later() {
    let ran = running(3, LAST_TIME + 1_000);
    let records = vec![
        interval_usage::sample(),
        failed(&running(2, LAST_TIME - 1_000)),
        ran.clone(),
    ];
    let (mut cx, shared) = page_of_scout(spent(records), "metrics");
    cx.simulate_click("usage-reasons-0");
    cx.run_until_parked();
    let shown = |cx: &TestAppContext| {
        [1, 2, 3].map(|event| cx.find(&format!("usage-call-{event}")).is_some())
    };
    assert_eq!(shown(&cx), [false, true, false], "{:?}", cx.texts());
    shared.borrow_mut().usage[2] = failed(&ran);
    block(&mut cx);
    assert_eq!(shown(&cx), [false, true, true], "{:?}", cx.texts());
}

#[test]
fn the_stats_are_sent_the_hour_under_way_alone() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let theirs = |event: u64, time: u64| harness::UsageRecord {
        agent: ATLAS,
        ..record(event, time, model("another-model", 50))
    };
    shared.borrow_mut().usage.push(theirs(3, LAST_TIME + 1_000));
    let (sent, asked) = block(&mut cx);
    let hours = (sent.iter()).filter_map(|one| match one {
        harness::Query::UsageStretches { from, to, .. }
        | harness::Query::UsageByAgent { from, to, .. } => Some((*from, *to)),
        _ => None,
    });
    let hour = LAST_TIME / HOUR * HOUR;
    let latest = (hour, hour + HOUR);
    assert_eq!(hours.collect::<Vec<_>>(), [latest, latest], "{sent:?}");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(cx.find("stats-agent-24").is_some(), "{:?}", cx.texts());

    cx.simulate_click("agent-12");
    cx.run_until_parked();
    shared.borrow_mut().usage.push(theirs(4, LAST_TIME + 2_000));
    let (sent, asked) = block(&mut cx);
    assert!(sent.is_empty() && asked.is_empty(), "{sent:?} {asked:?}");
}

#[test]
fn a_model_that_refuses_an_empty_list_is_left_until_a_reader_asks_again() {
    let mut net = Net::default();
    net.setups.clear();
    let (mut cx, _) = seated_in(TestAppContext::new(), net, EDDY, |cx| {
        cx.host()
            .handle::<Query<harness_provider_trait::Asked>>(|_| {
                Err(Error::new("unavailable", "the node is catching up"))
            });
        cx.open::<Agents>();
    });
    let asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<harness_provider_trait::Asked>>();
        let of_them_all = |query: &&harness_provider_trait::Query| {
            matches!(query, harness_provider_trait::Query::Providers { .. })
        };
        asked.iter().filter(of_them_all).count()
    };
    let refused = asked(&cx);
    block(&mut cx);
    assert_eq!(asked(&cx), refused);
    cx.simulate_click("agents-retry");
    cx.run_until_parked();
    assert!(asked(&cx) > refused);
}

#[test]
fn more_conversations_that_are_refused_say_so_and_are_asked_for_again() {
    let mut net = Net::default();
    let opened = (100..160).map(|id| thread(id, SCOUT, EDDY, "chat/general"));
    net.threads.extend(opened);
    let (mut cx, shared) = page_of_scout(net, "conversations");
    let numbers = |query: &harness::Query| matches!(query, harness::Query::SessionNumbers { .. });
    shared.borrow_mut().refuses = Some(numbers);
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    let unread = "agent-sessions-unread-refused";
    assert!(cx.find(unread).is_some(), "{:?}", cx.texts());
    assert_eq!(listed_now(&cx), (140..160).rev().collect::<Vec<u64>>());
    shared.borrow_mut().refuses = None;
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    assert!(cx.find(unread).is_none(), "{:?}", cx.texts());
    assert_eq!(listed_now(&cx), (120..160).rev().collect::<Vec<u64>>());
}
