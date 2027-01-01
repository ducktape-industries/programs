//! A turn from its request to its end.
use harness_provider_trait::HarnessProvider;

use super::*;

#[test]
fn a_turn_goes_to_its_agents_computer_begins_once_and_ends_with_its_last_word() {
    let world = world();
    let id = world.asks_for_a_turn();
    let expected = Handed {
        agent: world.agent,
        provider: PROGRAM.into(),
        command: CODER.into(),
        by: world.owner,
        questions_allowed: false,
        body: vec![BlobId::Sha256([1; 32])],
    };
    assert_eq!(world.handed(NODE), [expected]);
    let talk = Talk {
        name: TALK.into(),
        session: "s-1".into(),
    };
    let elsewhere = world.says(SPARE, &Op::Began { id, talk });
    assert_eq!(elsewhere.unwrap_err().code, code::UNAUTHORIZED);
    let too_early = world.says(NODE, &Op::Events(vec![event(id, 0, "early")]));
    assert_eq!(too_early.unwrap_err().code, code::WRONG_STATE);
    world.begins(id).unwrap();
    assert_eq!(world.heard(), [begins(id)]);
    assert_eq!(world.begins(id).unwrap_err().code, code::WRONG_STATE);
    world.ends(id, None).unwrap();
    assert_eq!(world.heard(), [begins(id), event(id, 1, "over")]);
    let answered = world.answers().pop().unwrap().unwrap();
    let answered: Response = abi::decode(&answered).unwrap();
    assert_eq!(answered.status, 200);
    assert_eq!(world.stage(id), None);
    assert_eq!(world.ends(id, None).unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn the_first_event_is_one_the_wire_reads() {
    let event = begins(3);
    let said = String::from_utf8(event.data).unwrap();
    let json = said.strip_prefix("data: ").unwrap().trim_end();
    let read: model_wire::Event = serde_json::from_str(json).unwrap();
    assert!(matches!(read, model_wire::Event::Block { index: 0, .. }));
}

#[test]
fn an_end_that_counts_events_nobody_heard_is_refused_and_the_turn_goes_on() {
    let world = world();
    let id = world.begun();
    let end = Op::End {
        id,
        last: Vec::new(),
        events: 4,
        answer: Vec::new(),
        forgets: None,
    };
    assert_eq!(
        world.says(NODE, &end).unwrap_err().code,
        code::INVALID_INPUT
    );
    assert_eq!(world.stage(id), Some(Stage::Begun));
}

#[test]
fn a_lost_session_is_forgotten_with_the_turn_that_found_it_gone() {
    let world = world();
    let id = world.begun();
    world.ends(id, None).unwrap();
    assert!(world.knows(PROGRAM, TALK));
    let id = world.asks_for_a_turn();
    let end = Op::End {
        id,
        last: Vec::new(),
        events: 0,
        answer: Vec::new(),
        forgets: Some(TALK.into()),
    };
    world.says(NODE, &end).unwrap();
    assert!(!world.knows(PROGRAM, TALK));
}

#[test]
fn a_talk_whose_first_turn_was_taken_back_before_its_agent_spoke_is_not_known() {
    let world = world();
    world.begun();
    world.withdraws();
    assert!(!world.knows(PROGRAM, TALK));
    let id = world.begun();
    world
        .says(NODE, &Op::Events(vec![event(id, 1, "It is dry.")]))
        .unwrap();
    world.withdraws();
    assert!(world.knows(PROGRAM, TALK));
    world.begun();
    world.withdraws();
    assert!(world.knows(PROGRAM, TALK), "its agent spoke in it before");
}

#[test]
fn a_result_is_there_for_the_turn_whether_it_waits_for_it_or_goes_on_without_it() {
    let world = world();
    let id = world.begun();
    let under_way = |call: &str| {
        let call = call.to_owned();
        world.says(NODE, &Op::UnderWay { id, call })
    };
    let result = |call: &str| {
        let of_the_turn = (id, call.to_owned());
        RETURNED.get(&world.reads(), &of_the_turn).unwrap()
    };
    world.returns("a");
    let returned = Some(vec![BlobId::Sha256([2; 32])]);
    assert_eq!(result("a"), returned);
    assert_eq!(under_way("a").unwrap_err().code, code::WRONG_STATE);
    under_way("b").unwrap();
    world.goes_on_without(&["a", "c"]);
    let goes_on_without = UNDER_WAY.all(&world.reads()).unwrap();
    assert_eq!(goes_on_without, [(id, "b".into()), (id, "c".into())]);
    for call in ["b", "c"] {
        world.returns(call);
        assert_eq!(result(call), returned, "{call}");
    }
    world.ends(id, None).unwrap();
    assert_eq!(RETURNED.all(&world.reads()).unwrap(), []);
    assert_eq!(UNDER_WAY.all(&world.reads()).unwrap(), []);
    world.returns("d");
    assert_eq!(world.refused().code, code::NOT_FOUND);
    world.goes_on_without(&["d"]);
    assert_eq!(world.refused().code, code::NOT_FOUND);
}

#[test]
fn a_result_its_agent_took_is_let_go_of_while_the_turn_goes_on() {
    let world = world();
    let id = world.begun();
    let result = world.chain.put_blob("part", b"a list".to_vec()).unwrap();
    let times_held = || {
        let host = world.chain.host(PROGRAM).borrow();
        host.lines.values().filter(|held| **held == result).count()
    };
    world.goes_on_without(&["a"]);
    for call in ["a", "b"] {
        world.told(call, Some(vec![result]));
    }
    assert_eq!(times_held(), 2);
    let had = model_wire::Event::Had { call: "a".into() };
    let had = Op::Events(vec![crate::event(id, 1, &had)]);
    world.says(NODE, &had).unwrap();
    let of_b = ((id, "b".to_owned()), vec![result]);
    assert_eq!(RETURNED.all(&world.reads()).unwrap(), [of_b]);
    assert_eq!(UNDER_WAY.all(&world.reads()).unwrap(), []);
    assert_eq!(times_held(), 1, "what came of the other call is the same");
    world.withdraws();
    assert_eq!(times_held(), 0);
}

#[test]
fn a_turn_taken_back_is_stopped_on_its_computer_and_can_be_asked_again() {
    let world = world();
    let id = world.begun();
    world.withdraws();
    assert_eq!(world.stage(id), None);
    let stopping = || STOPPING.all(&world.reads()).unwrap();
    assert_eq!(stopping(), [(NODE.to_vec(), id)]);
    let next = world.asks_for_a_turn();
    assert_ne!(next, id);
    world.says(SPARE, &Op::Stopped { id }).unwrap();
    assert_eq!(stopping().len(), 1, "it ran on another computer");
    world.says(NODE, &Op::Stopped { id }).unwrap();
    assert_eq!(stopping(), []);
}

#[test]
fn a_computer_that_runs_acp_no_more_leaves_no_turn_open() {
    let world = world();
    let id = world.begun();
    world.withdraws();
    let open = world.begun();
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    let here = world.chain.submit(by(OTHER_KEY), PROGRAM, &lost);
    let more: bool = abi::decode(&here.unwrap()).unwrap();
    assert!(!more);
    assert_eq!(world.stage(open), Some(Stage::Begun), "it is still placed");
    let unplace = halo::Op::Unplace { id: 0 };
    world
        .chain
        .submit(by(OWNER_KEY), halo::PROGRAM, &unplace)
        .unwrap();
    world.chain.submit(by(OTHER_KEY), PROGRAM, &lost).unwrap();
    assert_eq!(world.stage(open), None);
    assert_eq!(world.refused().code, pending_trait::NODE_LOST);
    assert_eq!(STOPPING.all(&world.reads()).unwrap(), []);
    assert_ne!(id, open);
    let next = world.asks_by(PROGRAM);
    assert!(
        world.waits_for_a_computer(next),
        "no computer has a command"
    );
}

#[test]
fn its_models_are_answered_on_the_chain_and_nothing_else_is_asked_of_it() {
    let world = world();
    let answered = |target: &str| {
        world.requests(Method::Get, target, Delivery::Whole);
        let answered = world.answers().pop().unwrap().unwrap();
        let answered: Response = abi::decode(&answered).unwrap();
        answered.body
    };
    let listed: Vec<model_wire::Offered> =
        serde_json::from_slice(&answered(model_wire::LISTED)).unwrap();
    let names: Vec<_> = listed.iter().map(|offered| offered.id.as_str()).collect();
    assert_eq!(names, [ITS_OWN_CHOICE]);
    let one = answered(&model_wire::model_path("gemini-4-neon"));
    let one: model_wire::Model = serde_json::from_slice(&one).unwrap();
    assert_eq!((one.provider.as_str(), one.window), (PROGRAM, None));
    world.requests(Method::Post, model_wire::SUMMARY, delivered());
    assert_eq!(world.refused().code, code::INVALID_INPUT);
    world.requests(Method::Post, model_wire::TURN, Delivery::Whole);
    assert_eq!(world.refused().code, code::INVALID_INPUT);
}

#[test]
fn a_request_waits_until_its_turn_has_begun() {
    let world = world();
    let waits = || {
        let ctx = world.reads();
        let asked = vec![delivered()];
        let waiting = <Acp as HarnessProvider>::waiting(&ctx, HARNESS.into(), asked);
        !waiting.unwrap().is_empty()
    };
    assert!(!waits());
    let id = world.asks_by(PROGRAM);
    assert!(waits(), "no computer has it yet");
    world.takes(NODE, id).unwrap();
    world.a_block_later();
    assert!(waits());
    world.begins(id).unwrap();
    assert!(!waits());
}
