//! What will wake a conversation again: its turn while it runs, nothing once the turn ended with
//! nothing under way, and the work it started until its end is told.
use super::schedule::{answered, schemed, turn};
use super::*;

pub(super) fn wakes_of(chain: &MockChain, thread: u64) -> Vec<Wake> {
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("harness answers wakes")
    };
    wakes
}

#[test]
fn a_conversation_wakes_for_its_turn_and_the_work_under_way_for_it_and_for_nothing_once_both_are_over()
 {
    let world = super::under_way::yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let asking = wakes_of(chain, thread);
    assert!(asking.contains(&Wake::Turn), "{asking:?}");

    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, said.clone(), "end_turn");
    let idle = wakes_of(chain, thread);
    assert!(idle.is_empty(), "nothing will wake it: {idle:?}");

    chain.at(5, 0);
    world.mention("m2", "build the Ark");
    let laid = super::under_way::lay("Ark");
    turn(&world, 6, &[("w1", "network_call", laid)]);
    super::under_way::rests(&world, 8);
    let wakes = wakes_of(chain, thread);
    assert!(matches!(&wakes[..], [Wake::UnderWay { .. }]), "{wakes:?}");
    let page = PageRequest::first(1);
    let paged = Query::WokenBy { thread, page };
    let Reply::WokenBy(paged) = chain.query(PROGRAM, &paged).unwrap() else {
        panic!("what wakes it answers as a page")
    };
    assert_eq!((paged.items, paged.next), (wakes.clone(), None));

    super::under_way::launch(&world, "Ark");
    chain.at(20, 0);
    chain.at(21, 0);
    let woken = wakes_of(chain, thread);
    assert!(woken.contains(&Wake::Turn), "{woken:?}");
    assert!(!woken.contains(&wakes[0]), "{woken:?}");
    chain.at(22, 0);
    model_says(chain, said, "end_turn");
    let idle = wakes_of(chain, thread);
    assert!(idle.is_empty(), "{idle:?}");
}

#[test]
fn what_will_wake_a_conversation_reads_no_run_that_ran() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let run = |entry: u64, ran: Option<crate::Ran>| crate::Booking {
        entry,
        agent: world.agent,
        thread: Some(thread),
        booked: 1,
        height: 1,
        target: chat::PROGRAM.into(),
        payload: Vec::new(),
        ran,
    };
    let ran = crate::Ran {
        height: 1,
        failed: false,
        text: String::new(),
    };
    for entry in 1_000..1_100 {
        crate::state::BOOKINGS.put(&ctx, &entry, &run(entry, Some(ran.clone())));
        crate::state::BOOKED.insert(&ctx, &(world.agent, entry));
    }
    crate::state::BOOKINGS.put(&ctx, &2_000, &run(2_000, None));
    crate::state::BOOKED.insert(&ctx, &(world.agent, 2_000));
    let from_before = wakes_of(chain, thread);
    assert!(from_before.contains(&Wake::Booking { entry: 2_000 }));
    crate::state::AHEAD.insert(&ctx, &(world.agent, 2_000));
    crate::state::AHEAD_KEPT.insert(&ctx, &world.agent);
    host.borrow_mut().work = Default::default();
    assert_eq!(wakes_of(chain, thread), from_before);
    let work = host.borrow().work;
    assert!(work.gets + work.scanned < 100, "{work:?}");
}

#[test]
fn wakes_for_no_conversation_is_not_found() {
    let world = schemed();
    let error = world
        .chain
        .query::<_, Reply>(PROGRAM, &Query::Wakes { thread: 404 })
        .unwrap_err();
    assert_eq!(error.code, code::NOT_FOUND, "{error:?}");
}

#[test]
fn a_pending_booking_wakes_the_bound_heir_but_not_an_unrelated_conversation() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ready." }]),
        "end_turn",
    );
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: "general".into(),
        },
    };
    let predecessor: u64 =
        abi::decode(&chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap();
    chain.at(5, 0);
    world.mention("m2", "book a run");
    let post = json!({ "post": {
        "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] }, "message_id": "booked-post",
        "blocks": [{ "paragraph": [{ "text": "ready", "marks": [] }] }],
        "in_timeline": false
    } });
    let book = json!({ "height": 30, "program": ::conversations::PROGRAM, "op": post });
    turn(&world, 6, &[("b1", "schedule_run", book)]);
    let entry = answered(chain, predecessor, "b1")["entry"]
        .as_u64()
        .unwrap();
    let pending = Wake::Booking { entry };
    assert!(wakes_of(chain, predecessor).contains(&pending));
    assert!(!wakes_of(chain, canonical).contains(&pending));
    chain.at(8, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Booked." }]),
        "end_turn",
    );
    chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::Close {
                thread: predecessor,
            },
        )
        .unwrap();
    assert!(!wakes_of(chain, predecessor).contains(&pending));
    let heir: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap();
    assert!(wakes_of(chain, heir).contains(&pending));
    let which = agents_trait::Which::These(vec![heir, canonical]);
    let standing = super::by_trait::works(chain, which);
    let wait = |id| {
        standing
            .iter()
            .find(|row| row.conversation == id)
            .unwrap()
            .waits_on
            .clone()
    };
    assert_eq!(wait(heir), Some(store::standings::On::Words("#30".into())));
    assert_eq!(wait(canonical), None);
    assert!(standing.iter().all(|row| row.booked_for.0.is_none()));
    assert!(!wakes_of(chain, predecessor).contains(&pending));
    assert!(!wakes_of(chain, canonical).contains(&pending));
    chain.at(31, 0);
    assert!(!wakes_of(chain, heir).contains(&pending));
}

#[test]
fn an_unnamed_booking_wakes_the_current_conversation_and_never_a_closed_one() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ready." }]),
        "end_turn",
    );
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: "general".into(),
        },
    };
    let bound: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap();
    chain.at(5, 0);
    world.mention("m2", "book a run for no conversation");
    let resume = abi::hex(&abi::encode(&Op::Resume { thread: canonical }));
    let book = json!({ "program": PROGRAM, "op": { "book": {
        "height": 30, "target": PROGRAM, "payload": resume, "thread": null
    } } });
    turn(&world, 6, &[("b1", "network_call", book)]);
    assert!(answered(chain, bound, "b1")["returned"].is_u64());
    let woken = wakes_of(chain, canonical);
    let pending = woken
        .iter()
        .find(|wake| matches!(wake, Wake::Booking { .. }))
        .cloned()
        .unwrap_or_else(|| panic!("the booking wakes the current conversation: {woken:?}"));
    assert!(!wakes_of(chain, bound).contains(&pending));
    chain.at(8, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Booked." }]),
        "end_turn",
    );
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: canonical })
        .unwrap();
    assert!(!wakes_of(chain, canonical).contains(&pending));
    assert!(!wakes_of(chain, bound).contains(&pending));
    let new = Op::NewThread { agent: world.agent };
    let fresh: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &new).unwrap()).unwrap();
    assert!(wakes_of(chain, fresh).contains(&pending));
    assert!(!wakes_of(chain, canonical).contains(&pending));
    assert!(!wakes_of(chain, bound).contains(&pending));
    chain.at(31, 0);
    assert!(!wakes_of(chain, fresh).contains(&pending));
}

#[test]
fn a_conversation_finds_its_own_among_all_its_agent_handed_on_and_booked() {
    let mut world = schemed();
    super::covers::seat_work(&mut world);
    let chain = &world.chain;
    let current = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let ranger = super::accounts::agent_on(&world, "Ranger", MODEL, PROVIDER);
    let by_ada = |op: Op| chain.submit(signed(ADA), PROGRAM, &op).unwrap();
    let room = |channel: &str| Place::Channel {
        channel: channel.into(),
    };
    let bound_to = |place: Place| -> u64 {
        let agent = world.agent;
        abi::decode(&by_ada(Op::OpenThread { agent, place })).unwrap()
    };
    let closed = |thread: u64| by_ada(Op::Close { thread });

    for channel in ["side", "yard", "gone", "kept"] {
        super::places::channel(&world, channel);
    }
    world.post(ADA, "yard", "y1", "a thread of its own");
    let general = bound_to(room("general"));
    let in_a_thread = bound_to(Place::Thread {
        channel: "yard".into(),
        root: 1,
    });
    let of_two = bound_to(room("side"));
    by_ada(Op::Bind {
        thread: of_two,
        place: room("yard"),
    });
    by_ada(Op::Bind {
        thread: of_two,
        place: Place::Resource {
            resource: super::covers::job("side"),
            root: None,
        },
    });
    let annex = ::conversations::Address::of(super::covers::change("annex"));
    super::covers::takes_in(&world, "side", annex.clone());
    let gone = bound_to(room("gone"));
    closed(gone);
    let taken_over = bound_to(room("kept"));
    closed(taken_over);
    let heir = bound_to(room("kept"));

    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let whole = |channel: &str| chat::room(channel).key();
    let block = ::conversations::Address::at(
        chat::room("general"),
        vec![::conversations::Part::new("block", "3")],
    );
    let tags = [
        (whole("general"), None, general),
        (whole("general"), Some(6), general),
        (block.root_key(), None, general),
        (whole("side"), None, of_two),
        (whole("yard"), Some(1), in_a_thread),
        (whole("yard"), Some(9), of_two),
        (annex.root_key(), None, of_two),
        (whole("gone"), None, current),
        (whole("lobby"), Some(1), current),
        (whole("kept"), None, heir),
    ];
    for (place, thread, _) in &tags {
        let tag = (world.agent, place.clone(), *thread, ranger);
        crate::posted::HANDED_BY.insert(&ctx, &tag);
    }
    let runs = [
        (Some(general), general),
        (Some(of_two), of_two),
        (Some(gone), current),
        (Some(taken_over), heir),
        (Some(9_999), current),
        (None, current),
    ];
    for (entry, (thread, _)) in (2_000..).zip(&runs) {
        let run = crate::Booking {
            entry,
            agent: world.agent,
            thread: *thread,
            booked: 1,
            height: 1,
            target: chat::PROGRAM.into(),
            payload: Vec::new(),
            ran: None,
        };
        crate::state::BOOKINGS.put(&ctx, &entry, &run);
        crate::state::BOOKED_FOR.put(&ctx, &entry, &1_798_758_900_000);
        crate::state::BOOKED.insert(&ctx, &(world.agent, entry));
        crate::state::AHEAD.insert(&ctx, &(world.agent, entry));
    }
    let every = [
        current,
        general,
        in_a_thread,
        of_two,
        gone,
        taken_over,
        heir,
    ];
    let told_to = |id: u64| {
        let booked = (2_000..).zip(&runs).filter(|(_, (_, to))| *to == id);
        let mut told: Vec<Wake> = booked.map(|(entry, _)| Wake::Booking { entry }).collect();
        let handed = tags.iter().filter(|(_, _, to)| *to == id);
        told.extend(handed.map(|(place, thread, _)| Wake::Handed {
            taker: ranger,
            place: place.clone(),
            thread: *thread,
        }));
        told
    };
    let in_order = |mut wakes: Vec<Wake>| {
        wakes.sort_by_key(abi::encode);
        wakes
    };
    let which = agents_trait::Which::These(vec![general, in_a_thread, of_two]);
    let standing = super::by_trait::works(chain, which);
    assert_eq!(standing.len(), 3);
    for row in standing {
        assert_eq!(row.waits_on, Some(store::standings::On::Account(ranger)));
        assert_eq!(row.booked_for.0, None);
    }
    for id in every {
        let mut told = wakes_of(chain, id);
        told.retain(|wake| matches!(wake, Wake::Booking { .. } | Wake::Handed { .. }));
        let expected = in_order(told_to(id));
        assert_eq!(in_order(told), expected, "conversation {id}");
    }

    let reads = |id: u64| {
        host.borrow_mut().work = Default::default();
        wakes_of(chain, id);
        host.borrow().work.gets
    };
    let before = reads(of_two);
    for root in 100..200 {
        let tag = (world.agent, whole("general"), Some(root), ranger);
        crate::posted::HANDED_BY.insert(&ctx, &tag);
    }
    assert_eq!(
        reads(of_two),
        before,
        "who hears a tag made elsewhere is not asked"
    );
}
