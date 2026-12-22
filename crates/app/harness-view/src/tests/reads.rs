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

fn roster_reads(cx: &TestAppContext) -> [usize; 3] {
    let harness = cx.host().requests::<Query<harness::Harness>>();
    let identity = cx.host().requests::<Query<Identity>>();
    let chat = cx.host().requests::<Query<chat::Chat>>();
    let agents = harness
        .iter()
        .filter(|query| matches!(query, harness::Query::Agents { .. }));
    let accounts = identity
        .iter()
        .filter(|query| matches!(query, identity::Query::List { .. }));
    let names = chat
        .iter()
        .filter(|query| matches!(query, chat::Query::Names { .. }));
    [agents.count(), accounts.count(), names.count()]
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
        .filter(|query| matches!(query, harness::Query::SessionNumbers { agent: SCOUT, .. }));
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
        "a conversation is read in one question: {asked:?}"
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
    let changes = cx.host().stand::<harness::Harness>();
    open_thread(&mut cx);
    {
        let mut net = shared.borrow_mut();
        net.threads[0].frames = 4;
        net.frames.push((7, post(4, "Is it fixed?")));
    }
    changes.moved();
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
fn a_block_that_moves_no_answer_asks_nothing() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    open_thread(&mut cx);
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    changes.moved();
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    assert_eq!(asked.len(), before, "{:?}", &asked[before..]);
}

#[test]
fn a_files_block_asks_harness_nothing() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    open_thread(&mut cx);
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    cx.host().stand::<files::Files>().moved();
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    assert_eq!(asked.len(), before, "{:?}", &asked[before..]);
}

#[test]
fn a_reply_that_grows_is_asked_for_from_after_the_pieces_held() {
    let net = Net {
        partials: vec![(7, streaming())],
        pieces: vec![harness::Piece {
            block: 0,
            seq: 13,
            text: "The log names the deploy".into(),
            starts: true,
        }],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    open_thread(&mut cx);
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let since: Vec<Option<u64>> = asked
        .iter()
        .filter_map(|query| match query {
            harness::Query::PartialSince { after, .. } => {
                Some(after.as_ref().map(|piece| piece.seq))
            }
            _ => None,
        })
        .collect();
    assert_eq!(since, [None, Some(13)], "{asked:?}");
}

#[test]
fn the_list_asks_each_agent_once_and_a_write_asks_none() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.run_until_parked();
    assert!(cx.has_text("1 open · 1 closed"), "{:?}", cx.texts());
    let names = chat::Query::Names {
        ids: vec!["deploys".into(), "general".into()],
    };
    let asked = cx.host().requests::<Query<chat::Chat>>();
    assert_eq!(asked.last(), Some(&names), "{asked:?}");
    let (cold, cards) = (roster_reads(&cx), cards_read(&cx));
    shared.borrow_mut().threads[0].closed = true;
    changes.moved();
    cx.run_until_parked();
    assert!(cx.has_text("0 open · 2 closed"), "{:?}", cx.texts());
    let warm = roster_reads(&cx);
    let moved: Vec<usize> = warm
        .iter()
        .zip(cold)
        .map(|(warm, cold)| warm - cold)
        .collect();
    assert_eq!(moved, [0, 0, 0]);
    assert_eq!(cards_read(&cx), cards, "each card's answer came by itself");
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let each = asked.iter().filter(|query| {
        matches!(
            query,
            harness::Query::Threads { .. }
                | harness::Query::Thread { .. }
                | harness::Query::Topic { .. }
        )
    });
    assert_eq!(each.count(), 0, "{asked:?}");
}

#[test]
fn a_roster_read_lands_though_a_write_comes_in_every_block() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.run_until_parked();
    let opens = |id: u64, place: &str| {
        let opened = thread(id, SCOUT, EDDY, place);
        shared.borrow_mut().threads.push(opened);
        changes.moved();
    };
    opens(11, "chat/ops");
    cx.run_until_parked();
    assert!(cx.has_text("2 open · 1 closed"), "{:?}", cx.texts());
    let one_read = cx.reports().len();
    opens(13, "chat/general");
    for _ in 0..2 * one_read {
        changes.moved();
        cx.tick(Vec::new());
    }
    assert!(cx.has_text("3 open · 1 closed"), "{:?}", cx.texts());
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
            .any(|q| matches!(q, harness::Query::SessionNumbers { agent: 12, .. }))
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
fn the_list_asks_model_once_for_each_provider_and_a_conversation_asks_it_nothing_of_serving() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    let ready = |cx: &TestAppContext| -> Vec<String> {
        let asked = cx.host().requests::<Query<model::Model>>().into_iter();
        let providers = asked.filter_map(|query| match query {
            model::Query::Ready { provider } => Some(provider),
            _ => None,
        });
        providers.collect()
    };
    let asked = ready(&cx);
    let named: std::collections::BTreeSet<&String> = asked.iter().collect();
    assert!(!named.is_empty());
    assert_eq!(named.len(), asked.len(), "{asked:?}");
    open_thread(&mut cx);
    assert_eq!(ready(&cx), asked);
    assert!(cx.has_text("No node"), "{:?}", cx.texts());
}

fn cards_read(cx: &TestAppContext) -> Vec<u64> {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let alone = asked.iter().filter_map(|query| match query {
        harness::Query::Card { agent } => Some(*agent),
        _ => None,
    });
    alone.collect()
}
