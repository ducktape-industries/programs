use super::*;

fn frames_asked(cx: &TestAppContext) -> Vec<harness::Query> {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    asked
        .into_iter()
        .filter(|query| {
            matches!(
                query,
                harness::Query::Frames { .. } | harness::Query::FramesFrom { .. }
            )
        })
        .collect()
}

fn wrote(height: u64, written: &[Written]) -> Option<Change> {
    Some(Change {
        height,
        keys: written.iter().map(Written::key).collect(),
    })
}

fn roster_reads(cx: &TestAppContext) -> [usize; 3] {
    let harness = cx.host().requests::<Query<harness::Harness>>();
    let identity = cx.host().requests::<Query<Identity>>();
    let chat = cx.host().requests::<Query<chat::Chat>>();
    let cards = harness
        .iter()
        .filter(|query| matches!(query, harness::Query::Cards { .. }));
    let accounts = identity
        .iter()
        .filter(|query| matches!(query, identity::Query::List { .. }));
    let names = chat
        .iter()
        .filter(|query| matches!(query, chat::Query::Names { .. }));
    [cards.count(), accounts.count(), names.count()]
}

fn open_thread(cx: &mut TestAppContext) {
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
}

#[test]
fn the_agent_screen_reads_interval_usage_instead_of_loaded_thread_tallies() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text("117"), "{:?}", cx.texts());
    let frames = frames_asked(&cx);
    assert!(frames.is_empty(), "{frames:?}");
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let listed = asked
        .iter()
        .filter(|query| matches!(query, harness::Query::SessionRows { .. }));
    assert!(listed.count() > 0, "{asked:?}");
    let each = asked.iter().filter(|query| {
        matches!(
            query,
            harness::Query::Threads { .. }
                | harness::Query::Tally { .. }
                | harness::Query::Topic { .. }
        )
    });
    assert_eq!(
        each.count(),
        0,
        "one read, never one per conversation: {asked:?}"
    );
}

#[test]
fn a_conversation_reads_frames_without_associating_call_state() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    open_thread(&mut cx);
    assert!(
        cx.has_text("Reading the deploy log first."),
        "{:?}",
        cx.texts()
    );
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let whole = asked.iter().any(|query| {
        matches!(
            query,
            harness::Query::Frames { .. } | harness::Query::Calls { .. }
        )
    });
    assert!(!whole, "{asked:?}");
    let call = harness::Query::Call {
        thread: 7,
        call: "toolu_01".into(),
    };
    assert!(!asked.contains(&call), "{asked:?}");
}

#[test]
fn a_new_frame_reads_only_the_frame_the_list_draws_after_those_held() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    open_thread(&mut cx);
    {
        let mut net = shared.borrow_mut();
        net.threads[0].frames = 4;
        net.frames.push((7, post(4, "Is it fixed?")));
    }
    let new = [Written::Thread(7), Written::Frame { thread: 7, seq: 4 }];
    changes.send(wrote(10, &new));
    cx.run_until_parked();
    assert!(cx.has_text("Is it fixed?"), "{:?}", cx.texts());
    let after = harness::Query::FramesFrom {
        thread: 7,
        from: 4,
        page: harness::PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    assert_eq!(frames_asked(&cx).last(), Some(&after));
}

#[test]
fn a_block_that_writes_another_conversation_reads_nothing() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    open_thread(&mut cx);
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    let elsewhere = [
        Written::Frame { thread: 9, seq: 1 },
        Written::Partial(9),
        Written::Call {
            thread: 9,
            call: "toolu_09".into(),
        },
    ];
    changes.send(wrote(10, &elsewhere));
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    assert_eq!(asked.len(), before, "{:?}", &asked[before..]);
}

#[test]
fn a_configuration_file_that_moved_reads_the_setup_and_no_frames() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stream::<Changes<files::Files>>();
    open_thread(&mut cx);
    let frames = frames_asked(&cx).len();
    let setups = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<harness::Harness>>();
        let setup = harness::Query::ThreadCard { thread: 7 };
        asked.iter().filter(|query| **query == setup).count()
    };
    let read = setups(&cx);
    let block = |height| {
        Some(Change {
            height,
            keys: vec![files::tables::HEAD.key()],
        })
    };
    changes.send(block(10));
    cx.run_until_parked();
    assert_eq!(setups(&cx), read, "the configuration file stayed");
    let path = shared.borrow().setups[0].path.clone();
    shared.borrow_mut().rewritten.push(path);
    changes.send(block(11));
    cx.run_until_parked();
    assert_eq!(frames_asked(&cx).len(), frames);
    assert_eq!(setups(&cx), read + 1, "the configuration file moved");
}

#[test]
fn a_files_block_stats_each_config_and_reads_no_card_whose_file_stayed() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let opened = cards_read(&cx);
    let changes = cx.host().stream::<Changes<files::Files>>();
    changes.send(Some(Change {
        height: 10,
        keys: vec![files::tables::HEAD.key()],
    }));
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let prompt = |query: &harness::Query| matches!(query, harness::Query::Agent { .. });
    assert!(!asked.iter().any(prompt), "{asked:?}");
    let stats = cx.host().requests::<Query<files::Files>>();
    let stat = |query: &files::Query| matches!(query, files::Query::Stat { .. });
    assert!(stats.iter().any(stat), "{stats:?}");
    assert_eq!(cards_read(&cx), opened);
}

#[test]
fn the_list_reads_three_things_and_a_write_one_card() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    cx.run_until_parked();
    assert!(cx.has_text("1 open · 1 closed"), "{:?}", cx.texts());
    let names = chat::Query::Names {
        ids: vec!["deploys".into(), "general".into()],
    };
    let asked = cx.host().requests::<Query<chat::Chat>>();
    assert_eq!(asked.last(), Some(&names), "{asked:?}");
    let cold = roster_reads(&cx);
    shared.borrow_mut().threads[0].closed = true;
    changes.send(wrote(10, &[Written::Thread(7), Written::Listed(SCOUT)]));
    cx.run_until_parked();
    assert!(cx.has_text("0 open · 2 closed"), "{:?}", cx.texts());
    let warm = roster_reads(&cx);
    let moved: Vec<usize> = warm
        .iter()
        .zip(cold)
        .map(|(warm, cold)| warm - cold)
        .collect();
    assert_eq!(moved, [0, 0, 0]);
    assert_eq!(cards_read(&cx).1, [SCOUT], "conversation 7's agent, alone");
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let each = asked.iter().filter(|query| {
        matches!(
            query,
            harness::Query::Card { .. }
                | harness::Query::Threads { .. }
                | harness::Query::Thread { .. }
                | harness::Query::Topic { .. }
        )
    });
    assert_eq!(each.count(), 0, "{asked:?}");
}

// duckpond writes harness in every block: a roster read that a write overtakes lands what it
// read, and the write reads once more after it. Thrown away for each write instead, the list
// stayed on its first read forever.
#[test]
fn a_roster_read_lands_though_a_write_comes_in_every_block() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    cx.run_until_parked();
    changes.send(wrote(10, &[Written::Agent(SCOUT)]));
    cx.run_until_parked();
    let one_read = cx.reports().len();
    shared
        .borrow_mut()
        .threads
        .push(thread(11, SCOUT, EDDY, "chat/ops"));
    for height in 11..11 + 2 * one_read as u64 {
        changes.send(wrote(height, &[Written::Agent(SCOUT)]));
        cx.tick(Vec::new());
    }
    assert!(cx.has_text("2 open · 1 closed"), "{:?}", cx.texts());
}

#[test]
fn agent_queries_do_not_wait_for_the_setup_answer() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.run_until_parked();
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    cx.host().never::<Query<harness::Harness>>();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let asked = &asked[before..];
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::Agent { agent: 12 }))
    );
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::SessionRows { .. }))
    );
    assert!(asked.iter().any(|q| matches!(q, harness::Query::Tools)));
}

#[test]
fn transcript_queries_do_not_wait_for_service_metadata() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    cx.host().never::<Query<model::Model>>();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let asked = &asked[before..];
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::Armed { thread: 7, .. }))
    );
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::PartialSince { thread: 7, .. }))
    );
}

#[test]
fn the_list_and_a_conversation_take_serving_from_harness_and_ask_model_nothing() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    open_thread(&mut cx);
    let asked = cx.host().requests::<Query<model::Model>>();
    let ready = asked
        .iter()
        .filter(|query| matches!(query, model::Query::Ready { .. }));
    assert_eq!(ready.count(), 0, "{asked:?}");
    assert!(cx.has_text("No node"), "{:?}", cx.texts());
}

fn cards_read(cx: &TestAppContext) -> (usize, Vec<u64>) {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let whole = (asked.iter())
        .filter(|query| matches!(query, harness::Query::Cards { .. }))
        .count();
    let alone = asked.iter().filter_map(|query| match query {
        harness::Query::AgentCard { agent } => Some(*agent),
        _ => None,
    });
    (whole, alone.collect())
}

#[test]
fn a_block_that_writes_nothing_the_roster_shows_reads_no_card() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let opened = cards_read(&cx);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    changes.send(Some(Change {
        height: 12,
        keys: vec![Written::Partial(7).key()],
    }));
    cx.run_until_parked();
    assert_eq!(cards_read(&cx), opened);
}
