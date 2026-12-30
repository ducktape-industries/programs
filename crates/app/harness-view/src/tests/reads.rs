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
    let things = cx.host().requests::<Query<resource_trait::Asked>>();
    let agents = harness
        .iter()
        .filter(|query| matches!(query, harness::Query::Setups { .. }));
    let accounts = identity
        .iter()
        .filter(|query| matches!(query, identity_role::Query::Who { .. }));
    [agents.count(), accounts.count(), things.len()]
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
    opens_the_conversation(&mut cx);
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
fn frames_that_come_fewer_a_page_than_asked_for_are_read_to_the_last() {
    let net = Net {
        frames_a_page: Some(1),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    assert!(
        cx.has_text("Reading the deploy log first."),
        "{:?}",
        cx.texts()
    );
    let asked = frames_asked(&cx);
    let goes_on = |query: &&harness::Query| matches!(query, harness::Query::FramesFrom { page, .. } if page.after.is_some());
    assert!(asked.iter().any(|query| goes_on(&query)), "{asked:?}");
}

#[test]
fn a_new_frame_reads_only_what_came_after_those_held() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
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
            limit: Some(40),
        },
    };
    assert_eq!(frames_asked(&cx).last(), Some(&after));
}

#[test]
fn a_block_that_moves_no_answer_asks_nothing() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    changes.moved();
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    assert_eq!(asked.len(), before, "{:?}", &asked[before..]);
}

#[test]
fn a_files_block_asks_harness_nothing() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    opens_the_conversation(&mut cx);
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    cx.host().stand::<files_trait::Asked>().moved();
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
    opens_the_conversation(&mut cx);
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
fn an_answers_words_murmur_as_they_come_and_not_those_it_opened_on_or_its_thinking() {
    use view::methods::{Haptic, HostHaptic};
    let piece = |block, seq| harness::Piece {
        block,
        seq,
        text: "more".into(),
        starts: false,
    };
    let net = Net {
        partials: vec![(7, streaming())],
        pieces: vec![piece(1, 13)],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    let comes = |cx: &mut TestAppContext, block, seq| {
        let grown = Partial {
            next_seq: seq + 1,
            ..streaming()
        };
        shared.borrow_mut().partials = vec![(7, grown)];
        shared.borrow_mut().pieces.push(piece(block, seq));
        changes.moved();
        cx.run_until_parked();
        cx.host().requests::<HostHaptic>()
    };
    opens_the_conversation(&mut cx);
    assert!(
        cx.host().requests::<HostHaptic>().is_empty(),
        "it was written before"
    );
    assert!(comes(&mut cx, 0, 14).is_empty(), "it is thinking");
    assert_eq!(comes(&mut cx, 1, 15), [Haptic::Murmur]);
}

#[test]
fn a_reply_that_begins_while_its_conversation_is_open_murmurs_from_its_first_words() {
    use view::methods::{Haptic, HostHaptic};
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    shared.borrow_mut().partials = vec![(7, streaming())];
    shared.borrow_mut().pieces = vec![harness::Piece {
        block: 1,
        seq: 13,
        text: "The slowdown".into(),
        starts: true,
    }];
    changes.moved();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Murmur]);
}

fn asks_in(cx: &TestAppContext, room: &str) -> bool {
    cx.has_text(&format!("in #{room} · waiting for the model {}", since()))
}

#[test]
fn the_list_asks_each_agent_once_and_a_write_asks_none() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.run_until_parked();
    assert!(asks_in(&cx, "general"), "{:?}", cx.texts());
    let named = |room: &str| {
        let what = resource_trait::What::Object {
            kind: rooms_trait::ROOM.into(),
            id: room.into(),
            part: Vec::new(),
        };
        resource_trait::Query::Describe { what }
    };
    let asked = cx.host().requests::<Query<resource_trait::Asked>>();
    let times = |room: &str| asked.iter().filter(|one| **one == named(room)).count();
    let by_the_list_and_by_stats = [times("general"), times("deploys"), asked.len()];
    assert_eq!(by_the_list_and_by_stats, [2, 1, 3], "{asked:?}");
    let (cold, cards) = (roster_reads(&cx), cards_read(&cx));
    shared.borrow_mut().threads[0].closed = true;
    changes.moved();
    cx.run_until_parked();
    assert!(cx.has_text("last in #general"), "{:?}", cx.texts());
    let warm = roster_reads(&cx);
    let moved: Vec<usize> = warm
        .iter()
        .zip(cold)
        .map(|(warm, cold)| warm - cold)
        .collect();
    assert_eq!(moved, [0, 0, 0]);
    assert_eq!(cards_read(&cx), cards, "what each does now came by itself");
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
        let mut opened = thread(id, SCOUT, EDDY, place);
        opened.asking = Asking::Asked { upto: 1 };
        shared.borrow_mut().threads.push(opened);
        changes.moved();
    };
    opens(11, "chat/release");
    cx.run_until_parked();
    assert!(asks_in(&cx, "release"), "{:?}", cx.texts());
    let one_read = cx.reports().len();
    opens(13, "chat/deploys");
    for _ in 0..2 * one_read {
        changes.moved();
        cx.tick(Vec::new());
    }
    assert!(asks_in(&cx, "deploys"), "{:?}", cx.texts());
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
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::ToolKinds { agent: 12 }))
    );
}

#[test]
fn transcript_queries_do_not_wait_for_service_metadata() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    cx.host().never::<Query<harness_provider_trait::Asked>>();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let asked = &asked[before..];
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::UnderWay { thread: 7, .. }))
    );
    assert!(
        asked
            .iter()
            .any(|q| matches!(q, harness::Query::PartialSince { thread: 7, .. }))
    );
}

#[test]
fn the_list_asks_once_whether_each_agent_would_be_answered_and_a_conversation_asks_no_more() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    let whose = |cx: &TestAppContext| -> Vec<harness::ServingOf> {
        let asked = cx.host().requests::<Query<harness::Harness>>().into_iter();
        let turns = asked.filter_map(|query| match query {
            harness::Query::Serving { of } => Some(of),
            _ => None,
        });
        turns.collect()
    };
    let new_ones = [SCOUT, ATLAS].map(harness::ServingOf::Agent);
    let at_work = [harness::ServingOf::Conversation(7)];
    let each = [new_ones.as_slice(), &at_work].concat();
    assert_eq!(whose(&cx), each);
    let of_model = cx.host().requests::<Query<harness_provider_trait::Asked>>();
    let counts = |one: &harness_provider_trait::Query| {
        matches!(one, harness_provider_trait::Query::Of { asker: None, .. })
    };
    assert!(!of_model.iter().any(counts), "{of_model:?}");
    opens_the_conversation(&mut cx);
    assert_eq!(whose(&cx), each);
    assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
}

fn cards_read(cx: &TestAppContext) -> Vec<u64> {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let alone = asked.iter().filter_map(|query| match query {
        harness::Query::AgentNow { agent } => Some(*agent),
        _ => None,
    });
    alone.collect()
}

fn cards_in(cx: &TestAppContext, name: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(name))
}

#[test]
fn a_renamed_agent_and_a_renamed_room_are_heard() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    cx.run_until_parked();
    assert!(cards_in(&cx, "Scout"), "{:?}", cx.texts());
    assert!(cards_in(&cx, "#general"), "{:?}", cx.texts());
    for account in &mut shared.borrow_mut().accounts {
        if account.number == SCOUT {
            account.card.name = "Ranger".into();
        }
    }
    for (_, name) in &mut shared.borrow_mut().rooms {
        if name == "general" {
            *name = "lobby".into();
        }
    }
    cx.host().stand::<Identity>().moved();
    cx.host().stand::<resource_trait::Asked>().moved();
    cx.run_until_parked();
    for said in ["Ranger", "#lobby"] {
        assert!(cards_in(&cx, said), "{said}: {:?}", cx.texts());
    }
    for gone in ["Scout", "#general"] {
        assert!(!cards_in(&cx, gone), "{gone}: {:?}", cx.texts());
    }
}

#[test]
fn a_room_renamed_is_heard_though_nothing_else_moved() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    cx.run_until_parked();
    assert!(cards_in(&cx, "#general"), "{:?}", cx.texts());
    for (_, name) in &mut shared.borrow_mut().rooms {
        if name == "general" {
            *name = "lobby".into();
        }
    }
    cx.host().stand::<resource_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cards_in(&cx, "#lobby"), "{:?}", cx.texts());
    assert!(!cards_in(&cx, "#general"), "{:?}", cx.texts());
}

#[test]
fn no_screen_reads_every_account_or_every_room() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    opens_the_conversation(&mut cx);
    let accounts = cx.host().requests::<Query<Identity>>();
    let rooms = cx.host().requests::<Query<rooms_trait::Asked>>();
    let everyone = |query: &&identity_role::Query| {
        matches!(
            query,
            identity_role::Query::Find {
                which: identity_role::Which::Every,
                ..
            }
        )
    };
    assert_eq!(accounts.iter().filter(everyone).count(), 0, "{accounts:?}");
    assert!(rooms.is_empty(), "{rooms:?}");
}

#[test]
fn a_conversation_lists_the_first_of_what_waits_and_counts_the_rest() {
    let mut net = Net::default();
    net.threads[0].held = 23;
    net.held = (0..23)
        .map(|n| {
            let author = Principal::Account(ADA);
            let text = format!("Ada wrote line {n}");
            (7, Body::Post { author, text })
        })
        .collect();
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    assert!(cx.find("held-19").is_some(), "{:?}", cx.texts());
    assert!(cx.find("held-20").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("and 3 more"), "{:?}", cx.texts());
}
