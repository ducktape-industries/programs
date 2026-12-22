//! What a block costs the open page: each write reads again only what it names, by name, and the
//! page then shows what reading it whole would show; a block that names nothing shown reads
//! nothing.
use super::*;
use view::methods::NamedChanges;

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

fn block(cx: &mut TestAppContext, written: &[Written]) -> Vec<harness::Query> {
    let before = harness_asked(cx).len();
    send(cx, written);
    cx.run_until_parked();
    harness_asked(cx).split_off(before)
}

fn send(cx: &TestAppContext, written: &[Written]) {
    let change = Change {
        height: 10,
        keys: written.iter().map(Written::key).collect(),
    };
    (cx.host().stream::<Changes<harness::Harness>>()).send(Some(change));
}

fn named(conversations: &[u64]) -> harness::Query {
    harness::Query::SessionRows {
        of: harness::SessionsOf::Named {
            conversations: conversations.to_vec(),
        },
        page: harness::PageRequest::every(),
    }
}

fn listed(closed: bool) -> harness::Query {
    let status = match closed {
        true => harness::SessionStatus::Closed,
        false => harness::SessionStatus::Live,
    };
    harness::Query::SessionRows {
        of: harness::SessionsOf::Listed {
            agent: SCOUT,
            status,
        },
        page: harness::PageRequest {
            after: None,
            limit: None,
        },
    }
}

#[test]
fn a_turn_reads_its_conversation_alone() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    (shared.borrow_mut().topics).push((7, "Payments are slow".into()));
    let turn = [
        Written::Thread(7),
        Written::Topic(7),
        Written::Tally(7),
        Written::Frame { thread: 7, seq: 4 },
        Written::Partial(7),
        Written::Heard(SCOUT),
    ];
    let asked = block(&mut cx, &turn);
    assert_eq!(asked, [named(&[7])]);
    assert!(cx.has_text("“Payments are slow”"), "{:?}", cx.texts());

    let others = [Written::Thread(9), Written::Tally(9), Written::Tally(3)];
    let asked = block(&mut cx, &others);
    assert_eq!(asked, [named(&[9])], "for the roster's card of its agent");
}

#[test]
fn a_conversation_that_opens_or_closes_reads_the_list_and_the_card() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    let card = harness::Query::AgentCard { agent: SCOUT };
    shared.borrow_mut().threads[0].closed = true;
    let asked = block(&mut cx, &[Written::Thread(7), Written::Listed(SCOUT)]);
    assert_eq!(asked.len(), 3, "{asked:?}");
    for one in [named(&[7]), listed(false), card.clone()] {
        assert!(asked.contains(&one), "{one:?}: {asked:?}");
    }
    assert!(cx.find("thread-7").is_none(), "{:?}", cx.texts());
    let opened = thread(11, SCOUT, EDDY, "chat/deploys");
    shared.borrow_mut().threads.push(opened);
    let bound = [
        Written::Thread(11),
        Written::Listed(SCOUT),
        Written::Bound(SCOUT),
    ];
    block(&mut cx, &bound);
    assert!(cx.find("thread-11").is_some(), "{:?}", cx.texts());
    let asked = block(&mut cx, &[Written::Listed(ATLAS), Written::Bound(ATLAS)]);
    assert_eq!(asked, [harness::Query::AgentCard { agent: ATLAS }]);
}

#[test]
fn what_blocks_write_while_a_read_is_out_is_read_once_when_it_lands() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    cx.host().never::<Query<harness::Harness>>();
    assert_eq!(block(&mut cx, &[Written::Thread(7)]), [named(&[7])]);
    for _ in 0..3 {
        let asked = block(&mut cx, &[Written::Thread(7), Written::Topic(7)]);
        assert!(asked.is_empty(), "one read is out: {asked:?}");
    }
    (shared.borrow_mut().topics).push((7, "Payments are slow".into()));
    let before = harness_asked(&cx).len();
    harness_lands(&mut cx, &shared);
    assert_eq!(harness_asked(&cx).split_off(before), [named(&[7])]);
    assert!(cx.has_text("“Payments are slow”"), "{:?}", cx.texts());
}

fn harness_lands(cx: &mut TestAppContext, net: &Shared) {
    harness_answers(cx, net);
    cx.host().answer_held::<Query<harness::Harness>>();
    cx.run_until_parked();
}

fn long_list() -> Net {
    let mut net = Net::default();
    let opened = (100..140).map(|id| thread(id, SCOUT, EDDY, "chat/general"));
    net.threads.extend(opened);
    net
}

fn listed_now(cx: &TestAppContext) -> Vec<u64> {
    let texts = cx.texts();
    let rows = texts
        .iter()
        .filter_map(|text| text.strip_prefix("#general · "));
    rows.filter_map(|number| number.parse().ok()).collect()
}

#[test]
fn the_next_page_asked_while_the_list_is_read_continues_the_list_that_lands() {
    let (mut cx, shared) = page_of_scout(long_list(), "conversations");
    assert_eq!(listed_now(&cx), (120..140).rev().collect::<Vec<u64>>());
    cx.host().never::<Query<harness::Harness>>();
    let opened = thread(200, SCOUT, EDDY, "chat/general");
    shared.borrow_mut().threads.push(opened);
    assert!(block(&mut cx, &[Written::Listed(SCOUT)]).contains(&listed(false)));
    let before = harness_asked(&cx).len();
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    let asked = harness_asked(&cx).split_off(before);
    assert!(asked.is_empty(), "the list is being read: {asked:?}");
    harness_lands(&mut cx, &shared);
    let mut both = vec![200];
    both.extend((101..140).rev());
    assert_eq!(listed_now(&cx), both);
}

#[test]
fn a_list_that_moves_while_its_next_page_is_read_is_read_when_that_lands() {
    let (mut cx, shared) = page_of_scout(long_list(), "conversations");
    cx.host().never::<Query<harness::Harness>>();
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    let mut closing = shared.borrow_mut();
    let newest = closing.threads.iter_mut().find(|row| row.id == 139);
    newest.expect("a row of the list").closed = true;
    drop(closing);
    let asked = block(&mut cx, &[Written::Listed(SCOUT)]);
    assert_eq!(asked, [harness::Query::AgentCard { agent: SCOUT }]);
    harness_lands(&mut cx, &shared);
    let mut left: Vec<u64> = (100..139).rev().collect();
    left.push(7);
    assert_eq!(listed_now(&cx), left);
}

#[test]
fn a_final_error_is_read_by_the_conversation_it_names_on_every_screen() {
    let home = seated(Net::default(), EDDY);
    let agent = page_of_scout(Net::default(), "conversations");
    let mut open = page_of_scout(Net::default(), "conversations");
    open.0.simulate_click("thread-7");
    open.0.run_until_parked();
    let screens = [
        (home, "stats-failing-7"),
        (agent, "thread-7-failing"),
        (open, "thread-failing"),
    ];
    let wrote = Written::FinalError {
        agent: SCOUT,
        thread: 7,
    };
    for ((mut cx, shared), badge) in screens {
        for failing in [vec![super::failing::failing(7, 1)], Vec::new()] {
            let stands = !failing.is_empty();
            shared.borrow_mut().failing = failing;
            let asked = block(&mut cx, std::slice::from_ref(&wrote));
            let lists = |one: &harness::Query| {
                matches!(
                    one,
                    harness::Query::FinalErrors { .. } | harness::Query::AllFinalErrors { .. }
                )
            };
            assert!(!asked.iter().any(lists), "{badge}: {asked:?}");
            assert!(asked.contains(&named(&[7])), "{badge}: {asked:?}");
            assert_eq!(
                cx.find(badge).is_some(),
                stands,
                "{badge}: {:?}",
                cx.texts()
            );
        }
    }
}

#[test]
fn another_page_opens_one_feed_and_the_cards_keep_theirs() {
    let (mut cx, _) = page_of_scout(Net::default(), "conversations");
    let feeds = |cx: &TestAppContext| {
        let followed = cx.host().requests::<NamedChanges>().into_iter();
        followed.filter(|of| of == harness::PROGRAM).count()
    };
    let before = feeds(&cx);
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    assert_eq!(feeds(&cx), before + 1);
}

#[test]
fn another_programs_block_reads_nothing_of_harness_on_the_page() {
    let (mut cx, _) = page_of_scout(Net::default(), "conversations");
    let before = harness_asked(&cx).len();
    let policies = cx.host().requests::<Query<ownership::Ownership>>().len();
    let pool = model::ask::Accounts {
        page: harness::PageRequest::every(),
    };
    let pool = program::Reads::read_under(&pool, model::PROGRAM).expect("it names its rows");
    let wrote = |keys| Some(Change { height: 10, keys });
    (cx.host().stream::<Changes<files::Files>>()).send(wrote(vec![files::tables::HEAD.key()]));
    (cx.host().stream::<Changes<model::Model>>()).send(wrote(pool));
    let eddy = Change {
        height: 10,
        keys: vec![identity::tables::ACCOUNTS.key(&EDDY)],
    };
    (cx.host().stream::<Changes<Identity>>()).send(Some(eddy));
    cx.run_until_parked();
    let asked = harness_asked(&cx).split_off(before);
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(
        cx.host().requests::<Query<ownership::Ownership>>().len(),
        policies
    );
}

#[test]
fn a_limit_that_ended_with_no_write_is_read_once_an_account_answers_a_call() {
    let (mut cx, _) = page_of_scout(Net::default(), "conversations");
    let ready = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<model::Model>>();
        (asked.iter())
            .filter(|query| matches!(query, model::Query::Ready { .. }))
            .count()
    };
    let rows = |read: &dyn program::Reads| read.read_under(model::PROGRAM).expect("it names them");
    let page = harness::PageRequest::every;
    let accounts = rows(&model::ask::Accounts { page: page() });
    let mut keys = rows(&model::ask::Usage { page: page() });
    keys.retain(|key| !accounts.contains(key));
    assert!(!keys.is_empty());
    let before = ready(&cx);
    (cx.host().stream::<Changes<model::Model>>()).send(Some(Change { height: 10, keys }));
    cx.run_until_parked();
    assert!(ready(&cx) > before);
}

#[test]
fn a_configuration_file_that_moved_reads_the_setup_and_not_the_conversations() {
    let (mut cx, shared) = page_of_scout(Net::default(), "conversations");
    let before = harness_asked(&cx).len();
    let path = shared.borrow().setups[0].path.clone();
    shared.borrow_mut().rewritten.push(path);
    let changes = cx.host().stream::<Changes<files::Files>>();
    changes.send(Some(Change {
        height: 10,
        keys: vec![files::tables::HEAD.key()],
    }));
    cx.run_until_parked();
    let asked = harness_asked(&cx).split_off(before);
    let setup = harness::Query::Agent { agent: SCOUT };
    assert!(asked.contains(&setup), "{asked:?}");
    let more = |one: &harness::Query| {
        matches!(
            one,
            harness::Query::SessionRows { .. }
                | harness::Query::Tools
                | harness::Query::UsageStats { .. }
        )
    };
    assert!(!asked.iter().any(more), "{asked:?}");
}

const RELAY: u64 = 40;

// Atlas runs outside harness, and the path Relay names is one files refuses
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

fn files_commits(cx: &TestAppContext) {
    let head = Change {
        height: 10,
        keys: vec![files::tables::HEAD.key()],
    };
    (cx.host().stream::<Changes<files::Files>>()).send(Some(head));
}

fn stats_asked(cx: &TestAppContext) -> Vec<String> {
    let asked = cx.host().requests::<Query<files::Files>>().into_iter();
    asked
        .filter_map(|query| match query {
            files::Query::Stat { path, .. } => Some(path),
            _ => None,
        })
        .collect()
}

#[test]
fn an_agent_whose_file_is_refused_holds_back_no_other_card() {
    let (mut cx, shared) = seated(two_with_no_file_to_read(), EDDY);
    shared.borrow_mut().threads[0].closed = true;
    files_commits(&cx);
    send(&cx, &[Written::Thread(7), Written::Listed(SCOUT)]);
    cx.run_until_parked();
    assert!(cx.has_text("0 open · 2 closed"), "{:?}", cx.texts());
    let stats = stats_asked(&cx);
    assert!(stats.contains(&"relay.md".to_owned()), "{stats:?}");
    assert!(!stats.contains(&String::new()), "{stats:?}");

    let asked = block(&mut cx, &[Written::Heard(SCOUT)]);
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(stats_asked(&cx), stats);

    let before = harness_asked(&cx).len();
    files_commits(&cx);
    cx.run_until_parked();
    let asked = harness_asked(&cx).split_off(before);
    assert!(
        asked.is_empty(),
        "the same refusal moved nothing: {asked:?}"
    );
}

#[test]
fn an_agent_kept_outside_harness_is_known_when_its_conversation_moves() {
    let (mut cx, _) = page_of_scout(two_with_no_file_to_read(), "conversations");
    let asked = block(&mut cx, &[Written::Thread(9), Written::Tally(9)]);
    assert_eq!(asked, [named(&[9])]);
}

#[test]
fn configuration_files_that_could_not_be_asked_about_are_asked_again() {
    let (mut cx, _) = page_of_scout(Net::default(), "conversations");
    let away = std::rc::Rc::new(std::cell::Cell::new(true));
    let link = away.clone();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match (link.get(), query) {
            (true, _) => Err(view::host::Error::new(
                "unavailable",
                "The node could not be reached",
            )),
            (false, files::Query::Stat { .. }) => Ok(files::Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            (false, other) => panic!("unexpected query: {other:?}"),
        });
    files_commits(&cx);
    cx.run_until_parked();
    let refused = stats_asked(&cx).len();
    away.set(false);
    block(&mut cx, &[Written::Thread(7), Written::Tally(7)]);
    let again = stats_asked(&cx).len();
    assert!(again > refused);
    block(&mut cx, &[Written::Thread(7), Written::Tally(7)]);
    assert_eq!(stats_asked(&cx).len(), again, "what landed is let go");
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

// the keys harness writes as it keeps `record`: the record's own and one for each hour's sum
fn kept_as(record: &harness::UsageRecord) -> Vec<Written> {
    let hour = record.time / HOUR * HOUR;
    let sums = harness::UsageFacet::of(record).into_iter();
    let mut written: Vec<Written> = sums
        .map(|facet| Written::Usage {
            agent: record.agent,
            facet,
            hour,
        })
        .collect();
    written.push(Written::Record {
        agent: record.agent,
        time: record.time,
    });
    written
}

fn shows_what_a_whole_read_shows(cx: &mut TestAppContext) {
    let kept_up = cx.texts();
    cx.simulate_click("usage-refresh");
    cx.run_until_parked();
    assert_eq!(kept_up, cx.texts());
}

#[test]
fn a_usage_write_reads_the_sums_it_names_and_the_page_shows_what_a_whole_read_does() {
    let running = record(2, LAST_TIME - 2 * HOUR, tool("pod_exec", None));
    let mut net = Net::default();
    net.usage.push(running.clone());
    let (mut cx, shared) = page_of_scout(net, "metrics");

    let answer = record(3, LAST_TIME + 1_000, model("another-model", 5_000));
    shared.borrow_mut().usage.push(answer.clone());
    let asked = block(&mut cx, &kept_as(&answer));
    let [harness::Query::UsageSums { sums, .. }] = &asked[..] else {
        panic!("one read of the sums named: {asked:?}")
    };
    let facets: Vec<&harness::UsageFacet> = sums.iter().map(|sum| &sum.facet).collect();
    let whole = facets
        .iter()
        .filter(|facet| ***facet == harness::UsageFacet::Whole);
    assert_eq!((whole.count(), facets.len()), (2, 4), "{sums:?}");
    assert!(cx.has_text("another-model"), "{:?}", cx.texts());
    assert!(cx.has_text("5,117"), "{:?}", cx.texts());
    shows_what_a_whole_read_shows(&mut cx);

    let ended = harness::UsageRecord {
        finished: Some(LAST_TIME + 2_000),
        kind: tool("pod_exec", Some(true)),
        ..running
    };
    shared.borrow_mut().usage[1] = ended.clone();
    let asked = block(&mut cx, &kept_as(&ended));
    assert!(
        matches!(&asked[..], [harness::Query::UsageSums { .. }]),
        "a tool that ends hours after it began moves the hour it began in: {asked:?}"
    );
    shows_what_a_whole_read_shows(&mut cx);
}

#[test]
fn usage_of_another_agent_or_out_of_the_range_reads_nothing() {
    let (mut cx, _) = page_of_scout(Net::default(), "metrics");
    let mut theirs = record(2, LAST_TIME, model("m", 1));
    theirs.agent = ATLAS;
    assert!(block(&mut cx, &kept_as(&theirs)).is_empty());
    let after = record(3, NOW + 2 * HOUR, model("m", 1));
    assert!(block(&mut cx, &kept_as(&after)).is_empty());
}

#[test]
fn a_record_written_joins_the_newest_calls_read_by_its_time() {
    let (mut cx, shared) = page_of_scout(Net::default(), "calls");
    let answer = record(3, LAST_TIME + 1_000, model("another-model", 5_000));
    shared.borrow_mut().usage.push(answer.clone());
    let asked = block(&mut cx, &kept_as(&answer));
    let calls: Vec<&harness::Query> = (asked.iter())
        .filter(|one| matches!(one, harness::Query::UsageCalls { .. }))
        .collect();
    let alone = harness::Query::UsageCalls {
        agent: SCOUT,
        from: answer.time,
        to: answer.time + 1,
        facet: None,
        page: harness::PageRequest::every(),
    };
    assert_eq!(calls, [&alone]);
    assert!(cx.find("usage-call-3").is_some(), "{:?}", cx.texts());
    assert!(cx.find("usage-call-1").is_some(), "{:?}", cx.texts());
    let kept_up = cx.texts();
    for tab in ["agent-tab-metrics", "agent-tab-calls"] {
        cx.simulate_click(tab);
        cx.run_until_parked();
    }
    assert_eq!(kept_up, cx.texts(), "the tab opened anew reads it whole");
}

#[test]
fn the_stats_read_the_sum_of_the_agent_that_spent_alone() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let mut answer = record(3, LAST_TIME + 1_000, model("another-model", 5_000));
    answer.agent = ATLAS;
    shared.borrow_mut().usage.push(answer.clone());
    let asked = block(&mut cx, &kept_as(&answer));
    let sums: Vec<u64> = (asked.iter())
        .filter_map(|one| match one {
            harness::Query::UsageSums { sums, .. } => Some(sums.iter().map(|sum| sum.agent)),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(sums, [ATLAS]);
    let whole = |one: &harness::Query| {
        matches!(
            one,
            harness::Query::UsageByAgent { .. } | harness::Query::AllFinalErrors { .. }
        )
    };
    assert!(!asked.iter().any(whole), "{asked:?}");
    assert!(cx.find("stats-agent-24").is_some(), "{:?}", cx.texts());

    cx.simulate_click("agent-12");
    cx.run_until_parked();
    let asked = block(&mut cx, &kept_as(&answer));
    assert!(asked.is_empty(), "no other screen shows them: {asked:?}");
}
