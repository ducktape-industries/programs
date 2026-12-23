//! A call that answers only that it started (a stream, a wait) asks the model nothing: its turn
//! rests until a note, an end, a wait's event or a message arrives, unless the call was detached
//! or another call of the turn brings a result back.
use super::service_tools::{asked, event, local, told, turn};
use super::*;
use crate::config::{PromptConfig, ToolContinuation};

const MODES: [ToolContinuation; 2] = [ToolContinuation::Async, ToolContinuation::Sync];

const ENDED: &str = "event: ended\ndata: {\"id\": 7, \"exit_code\": 0}";

fn configured(world: World, mode: ToolContinuation) -> World {
    let prompt = PromptConfig {
        config: scout(),
        pin: pin_of(PROVIDER),
        tool_continuation: mode,
        also_posts_in: Vec::new(),
    };
    commit(&world.chain, ADA, CONFIG, &prompt.write());
    world
}

fn assert_rests(chain: &MockChain, thread: u64) {
    let row = thread_row(chain, thread);
    let standing = (row.asking, row.open_calls, row.due());
    assert_eq!(standing, (Asking::Idle, 0, false));
    assert!(called(chain).is_empty(), "nothing asks the model");
}

fn streams(chain: &MockChain) -> RequestRow {
    let height = chain.env(harness()).height;
    chain.at(height + 1, 0);
    chain.at(height + 2, 0);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    row
}

fn sent(chain: &MockChain) -> String {
    let height = chain.env(harness()).height;
    chain.at(height + 1, 0);
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["messages"].to_string()
}

fn bash() -> Value {
    json!({ "command": "cargo test" })
}

#[test]
fn a_turn_of_one_streamed_call_rests_until_the_stream_ends() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "build it", Some(WINDOW));
        turn(chain, 3, &[("b1", "bash", bash())]);
        assert!(!result_of(chain, thread, "b1").1);
        assert_rests(chain, thread);
        let row = streams(chain);
        event(chain, &row, 0, "event: alive\ndata: {}");
        assert_rests(chain, thread);
        event(chain, &row, 1, ENDED);
        let messages = sent(chain);
        assert!(messages.contains("exit_code"), "{messages}");
        assert!(messages.contains("streaming"), "{messages}");
        assert!(!messages.contains(Body::RECEIPT), "{messages}");
    }
}

#[test]
fn a_note_and_a_message_are_each_asked_at_once_while_the_stream_goes_on() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "build it", Some(WINDOW));
        turn(chain, 3, &[("b1", "bash", bash())]);
        let row = streams(chain);
        event(chain, &row, 0, "event: note\ndata: {\"line\":\"placed\"}");
        assert!(sent(chain).contains("placed"));
        model_says(
            chain,
            json!([{ "type": "text", "text": "Placed." }]),
            "end_turn",
        );
        assert_rests(chain, thread);
        world.mention("m2", "how is it going?");
        assert!(sent(chain).contains("how is it going?"));
        assert_eq!(asked(chain).len(), 1, "the stream goes on");
    }
}

#[test]
fn a_streamed_call_beside_a_result_call_asks_once_the_result_is_in() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "build it and list", Some(WINDOW));
        chain.at(3, 0);
        let list = json!({ "path": "/shared" });
        let uses = json!([
            tool_use("b1", "bash", bash()),
            tool_use("l1", "files_list", list)
        ]);
        model_says(chain, uses, "tool_use");
        chain.at(4, 0);
        let_call_run(chain, "b1");
        let_call_run(chain, "l1");
        assert!(!result_of(chain, thread, "l1").1);
        let messages = sent(chain);
        assert!(messages.contains("streaming"), "{messages}");
        assert!(!messages.contains(Body::RECEIPT), "{messages}");
    }
}

#[test]
fn a_detached_start_asks_the_model_at_once() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "build it, then go on", Some(WINDOW));
        let detached = json!({ "command": "cargo test", "detach": true });
        turn(chain, 3, &[("b1", "bash", detached)]);
        assert!(!result_of(chain, thread, "b1").1);
        assert!(sent(chain).contains("streaming"));
    }
}

#[test]
fn a_start_that_lands_before_its_reply_is_recorded_rests_the_same_way() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let fixture = crate::wire::tests::TOOL_USE
        .replace("get_balance", "bash")
        .replace("asset", "command")
        .replace("USDC", "true");
    let events = adapted::adapted(&crate::wire::tests::events(&fixture));
    let (last, before) = events.split_last().unwrap();
    let stream = |seq: usize, data: &[u8]| {
        let event = model::Event {
            id: request.id,
            seq: seq as u64,
            data: data.to_vec(),
        };
        by_node(chain, &model::Op::Events(vec![event])).unwrap();
    };
    for (seq, data) in before.iter().enumerate() {
        stream(seq, data);
    }
    chain.at(4, 0);
    chain.at(5, 0);
    let asking = thread_row(chain, thread).asking;
    assert!(matches!(asking, Asking::Asked { .. }), "{asking:?}");
    assert_eq!(thread_row(chain, thread).open_calls, 0, "the call answered");
    stream(before.len(), last);
    let ended = model::Op::End {
        id: request.id,
        events: events.len() as u64,
        end: model::End::Complete(abi::encode(&http::Response {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
            body: Vec::new(),
        })),
    };
    by_node(chain, &ended).unwrap();
    assert_rests(chain, thread);
    let started = frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Arrived { failed: false, .. }));
    assert!(started, "the start is kept for the next request");
}

#[test]
fn a_wait_rests_its_turn_and_a_refused_one_asks() {
    for mode in MODES {
        for (height, rests) in [(50, true), (2, false)] {
            let world = configured(super::schedule::schemed(), mode);
            let chain = &world.chain;
            let thread = world.opened("m1", "wake me", Some(WINDOW));
            let wait = json!({ "event": { "height": height } });
            turn(chain, 3, &[("w1", "wait_for", wait)]);
            assert_eq!(result_of(chain, thread, "w1").1, !rests);
            match rests {
                true => assert_rests(chain, thread),
                false => assert_eq!(called(chain).len(), 1, "the refusal asks"),
            }
        }
    }
}

#[test]
fn a_stream_that_could_not_be_sent_wakes_the_turn_that_rests_on_it() {
    let unbound: ::program::Roles = ::program::MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != abi::role::EGRESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let world = local(world_founded(PROGRAM, unbound));
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("b1", "bash", bash())]);
    assert_rests(chain, thread);
    let height = chain.env(harness()).height;
    chain.at(height + 1, 0);
    chain.at(height + 2, 0);
    let messages = sent(chain);
    assert!(messages.contains("not-started"), "{messages}");
}

#[test]
fn a_place_shows_its_agent_waiting_on_a_stream_until_the_turn_its_end_wakes_is_over() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("b1", "bash", bash())]);
    let states = || -> Vec<ActivityState> {
        let shown = Query::Activity {
            channel: "general".into(),
            page: PageRequest::first(1),
            tool_limit: None,
        };
        let Reply::Activity(page) = chain.query(PROGRAM, &shown).unwrap() else {
            panic!("Activity answers Activity")
        };
        page.items.into_iter().map(|row| row.state).collect()
    };
    assert_eq!(states(), [ActivityState::Waiting]);
    let row = streams(chain);
    event(chain, &row, 0, ENDED);
    assert_eq!(states(), [ActivityState::Preparing], "where it was asked");
    let height = chain.env(harness()).height;
    chain.at(height + 1, 0);
    let green = json!([{ "type": "text", "text": "Green." }]);
    model_says(chain, green, "end_turn");
    assert_rests(chain, thread);
    assert!(states().is_empty());
}

#[test]
fn a_rest_beside_a_stream_that_has_just_opened_is_told_nothing() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("b1", "bash", bash())]);
    assert!(told(chain, thread).is_empty(), "its end is still to come");
    assert_rests(chain, thread);
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    assert_eq!(wakes, [Wake::Stream { watch: 1 }]);
}
