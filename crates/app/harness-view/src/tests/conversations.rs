use super::*;

#[test]
fn the_manager_starts_or_forks_a_conversation_from_the_agent_page() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(view::methods::encode(&11u64))));
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-new-thread");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-fork-thread");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [
            harness::Op::NewThread { agent: SCOUT },
            harness::Op::ForkThread { agent: SCOUT }
        ]
    );
}

#[test]
fn only_the_manager_sees_new_and_fork() {
    let (mut cx, _) = seated(Net::default(), ADA);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(cx.find("agent-new-thread").is_none());
    assert!(cx.find("agent-fork-thread").is_none());
}

#[test]
fn a_conversation_says_whether_it_is_the_agents_current_one() {
    for current in [Some(7), None] {
        let mut net = Net::default();
        net.setups[0].current = current;
        let (mut cx, _) = seated(net, EDDY);
        opens_the_conversation(&mut cx);
        opens_its_usage(&mut cx);
        let says_so = cx.find("thread-current").is_some();
        assert_eq!(says_so, current.is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn closing_a_conversation_says_whether_it_is_the_current_one() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-sessions-closed");
    cx.run_until_parked();
    presses(&mut cx, &["thread-3", "conversation-usage"]);
    assert!(
        cx.find("thread-close").is_none(),
        "a closed conversation closes no more"
    );

    let mut net = Net::default();
    net.threads[1].closed = false;
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    presses(&mut cx, &["thread-3", "conversation-usage"]);
    cx.simulate_click("thread-close");
    cx.run_until_parked();
    assert!(
        cx.has_text(
            "Close this conversation? It is not the agent's current one, so nothing more reaches it."
        ),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_conversation_reads_by_its_number_and_its_room_by_the_name_chat_gives_it() {
    const ROOM: &str = "channel-18df5a416a71b5fa-1792250406982472";
    let mut net = Net::default();
    net.rooms.push((ROOM.to_owned(), "payments".to_owned()));
    net.threads[0].place = format!("chat/{ROOM}");
    net.threads[0].title = format!("chat channel {ROOM}");
    let (mut cx, _) = seated(net, EDDY);
    let sentence = format!("in #payments · waiting for the model {}", since());
    assert!(cx.has_text(&sentence), "{sentence}: {:?}", cx.texts());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(cx.has_text("#payments · 7"), "{:?}", cx.texts());
    presses(&mut cx, &["thread-7", "conversation-tab-progress"]);
    assert!(cx.has_text("#payments · 7"), "{:?}", cx.texts());
    assert!(
        cx.texts().iter().all(|text| !text.contains(ROOM)),
        "{:?}",
        cx.texts()
    );
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("#payments · 7")
    );
}

#[test]
fn a_conversation_with_no_place_yet_reads_by_its_number_in_the_agents_sentence() {
    let mut net = Net::default();
    net.threads[0].place = String::new();
    net.threads[0].asking = Asking::Idle;
    let (cx, _) = seated(net, EDDY);
    assert!(cx.has_text("last in Conversation 7"), "{:?}", cx.texts());
}

#[test]
fn the_strip_says_what_the_conversation_did_last_or_that_it_closed() {
    let mut net = Net::default();
    net.threads[0].asking = Asking::Idle;
    net.threads[0].last_stop = Some(Stop::EndTurn);
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    let last = format!(
        "3 frames · last at {}, {}",
        view::design::clock(LAST_TIME),
        view::design::day(LAST_TIME)
    );
    for text in ["Idle", "Answered", last.as_str()] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    presses(&mut cx, &["used-back", "conversation-back"]);
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-sessions-closed");
    cx.run_until_parked();
    presses(&mut cx, &["thread-3", "conversation-usage"]);
    for text in ["Closed", "0 frames · closed at block 9,003"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn where_an_entry_is_copies_on_a_press() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    opens_the_conversation(&mut cx);
    presses(
        &mut cx,
        &[
            "step-1-0-press",
            "step-1-0-meta",
            "step-2-0-press",
            "step-2-0-meta",
        ],
    );
    assert_eq!(
        cx.host().requests::<ClipboardWrite>(),
        [
            "#1 · block 9,001 · timestamp 1760000001000",
            "#2 · block 9,002 · timestamp 1760000002000 · snapshot abababababab"
        ]
    );
}

#[test]
fn a_write_in_flight_says_what_it_does_until_its_block() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    from_menu(&mut cx, "remove");
    cx.run_until_parked();
    cx.simulate_click("agent-remove-confirm");
    cx.run_until_parked();
    assert!(cx.has_text("Taking Scout back"), "{:?}", cx.texts());
    assert!(
        cx.has_text("sent · waiting for the block"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_agents_topic_shows_beside_its_conversation_and_never_in_place_of_its_name() {
    const TOPIC: &str = "Finding why payments is slow";
    let net = Net {
        topics: vec![(7, TOPIC.into())],
        ..Net::default()
    };
    let quoted = format!("“{TOPIC}”");
    let (mut cx, _) = seated(net, EDDY);
    let sentence = format!("in #general · waiting for the model {} · {quoted}", since());
    assert!(cx.has_text(&sentence), "{sentence}: {:?}", cx.texts());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert_eq!(written(&cx, "thread-7-line"), [TOPIC]);
    presses(&mut cx, &["thread-7"]);
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("#general · 7")
    );
    opens_its_usage(&mut cx);
    for phone in [false, true] {
        cx.simulate_touch(phone);
        cx.run_until_parked();
        assert!(cx.has_text("#general · 7"), "{:?}", cx.texts());
        assert_eq!(written(&cx, "thread-topic"), [quoted.as_str()]);
    }
}

#[test]
fn an_agent_shows_its_open_conversations_and_its_closed_ones_a_page_at_a_time() {
    let mut net = Net::default();
    for id in 100..100 + HARNESS_LISTED as u64 {
        let mut closed = thread(id, SCOUT, EDDY, "chat/general");
        closed.closed = true;
        net.threads.push(closed);
    }
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(cx.find("thread-7").is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("thread-3").is_none(),
        "a closed conversation waits behind Closed"
    );
    assert!(cx.find("agent-sessions-more").is_none());
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-sessions-closed");
    cx.run_until_parked();
    assert!(cx.find("thread-7").is_none(), "{:?}", cx.texts());
    assert!(cx.find("thread-119").is_some());
    assert!(
        cx.find("thread-3").is_none(),
        "the oldest closed one is on the next page"
    );
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-sessions-more");
    cx.run_until_parked();
    assert!(cx.find("thread-3").is_some(), "{:?}", cx.texts());
    assert!(cx.find("thread-100").is_some());
    assert!(cx.find("agent-sessions-more").is_none());
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let whole = asked.iter().filter(|query| {
        matches!(
            query,
            harness::Query::Conversations { .. } | harness::Query::ConversationModels { .. }
        )
    });
    assert_eq!(whole.count(), 0, "the agent page reads no whole history");
}

#[test]
fn the_list_titles_nothing_past_the_views_own_name() {
    let (cx, _) = seated(Net::default(), EDDY);
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("")
    );
}
