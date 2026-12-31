//! A call that answers only that it started (a stream) asks the model nothing: its turn rests until a
//! shell's note, an end or a message arrives, unless the call was detached or another call of the turn
//! brings a result back.
use abi::open::{Later, Open};

use super::service_tools::{asked, event, local, told, turn};
use super::sessions::works;
use super::under_way::stands;
use super::*;
use crate::config::{PromptConfig, ToolContinuation};

pub(super) const MODES: [ToolContinuation; 2] = [ToolContinuation::Async, ToolContinuation::Sync];

const ENDED: &str = "event: ended\ndata: {\"id\": 7, \"exit_code\": 0}";

pub(super) fn configured(world: World, mode: ToolContinuation) -> World {
    let prompt = PromptConfig {
        config: scout(),
        pin: pin_of(PROVIDER),
        tool_continuation: mode,
        also_posts_in: Vec::new(),
        keep_at_work: None,
        sizes: Default::default(),
    };
    commit(&world.chain, ADA, CONFIG, &prompt.write());
    world
}

pub(super) fn assert_rests(chain: &MockChain, thread: u64) {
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

pub(super) fn sent(chain: &MockChain) -> String {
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
fn a_call_that_only_started_its_work_is_told_back_when_that_work_is_over() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "build it", Some(WINDOW));
        let is_back = |from: u64| {
            let told = super::gists::told(chain, thread, from).concat();
            told.contains(&super::gists::came_back("b1", &[]))
        };
        turn(chain, 3, &[("b1", "bash", bash())]);
        let row = streams(chain);
        assert!(!is_back(1), "its answer says only that it started");
        event(chain, &row, 0, "event: note\ndata: {\"line\":\"placed\"}");
        assert!(sent(chain).contains("placed"));
        let placed = json!([{ "type": "text", "text": "Placed." }]);
        model_says(chain, placed, "end_turn");
        assert!(!is_back(1), "a note is no end");
        let heard = thread_row(chain, thread).frames;
        event(chain, &row, 1, ENDED);
        assert!(sent(chain).contains("exit_code"));
        assert!(is_back(heard + 1), "to who read all before its end");
        assert!(is_back(1), "to who reads it from the start");
    }
}

#[test]
fn a_streamed_call_beside_a_result_call_asks_once_the_result_is_in() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "build it and list", Some(WINDOW));
        chain.at(3, 0);
        let uses = json!([
            tool_use("b1", "bash", bash()),
            tool_use("l1", "network_accounts", json!({}))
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
        by_node(chain, NodeSaid::Events(vec![event])).unwrap();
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
    let ended = NodeSaid::End {
        id: request.id,
        events: events.len() as u64,
        end: model::End::Complete(abi::encode(&http::Response {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
            body: Vec::new(),
        })),
    };
    by_node(chain, ended).unwrap();
    assert_rests(chain, thread);
    let started = frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Arrived { failed: false, .. }));
    assert!(started, "the start is kept for the next request");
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
    assert!(!result_of(chain, thread, "b1").1);
    let messages = sent(chain);
    assert!(messages.contains("not-started"), "{messages}");
}

#[test]
fn a_place_shows_its_agent_again_once_the_end_of_its_stream_wakes_it() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("b1", "bash", bash())]);
    let states = || -> Vec<ActivityState> {
        let shown = super::public_activity::shown(chain);
        shown.into_iter().map(|mark| mark.state).collect()
    };
    assert!(
        states().is_empty(),
        "one that waits on its stream is not at work"
    );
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

fn turns_now(chain: &MockChain, conversation: u64) -> Vec<TurnNow> {
    let conversations = vec![conversation];
    let asked = Query::TurnsNow { conversations };
    let Reply::TurnsNow(turns) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("TurnsNow answers TurnsNow")
    };
    turns.iter().filter_map(Open::read).collect()
}

#[test]
fn a_turn_said_by_a_harness_from_before_tools_had_icons_is_read_with_none() {
    let kind = Some(crate::ToolKind::Looks);
    let before = abi::encode(&(7u64, 2u64, "reading a file".to_owned(), kind));
    let read = Open::<TurnNow>::carried(before).read().expect("a turn");
    let said = (read.conversation, read.tools, read.kind, read.icon);
    assert_eq!(said, (7, 2, kind, Later(None)));
}

#[test]
fn an_agent_is_at_work_through_every_step_of_a_turn() {
    for mode in MODES {
        let world = configured(local(world()), mode);
        let chain = &world.chain;
        let thread = world.opened("m1", "list it", Some(WINDOW));
        let goes_on = |step: &str| {
            let at_work = works(chain).into_iter().map(|work| work.conversation);
            assert_eq!(at_work.collect::<Vec<_>>(), [thread], "{step}");
            assert_ne!(stands(chain, thread).asking, Asking::Idle, "{step}");
        };
        goes_on("its model is asked");
        chain.at(3, 0);
        let uses = json!([tool_use("l1", "network_accounts", json!({}))]);
        model_says(chain, uses, "tool_use");
        let row = thread_row(chain, thread);
        assert_eq!((row.asking, row.open_calls), (Asking::Idle, 1));
        goes_on("its call runs and its model is asked nothing");
        chain.at(4, 0);
        let_call_run(chain, "l1");
        goes_on("its model reads what came back");
        chain.at(5, 0);
        let (request, _) = open_request(chain);
        let busy = json!({ "type": "error", "error": { "type": "overloaded_error", "message": "Overloaded" } });
        answer(chain, &request, Answer::Output(response(529, busy)));
        assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
        goes_on("its model was busy and is asked again in the next block");
        chain.at(6, 0);
        chain.at(7, 0);
        let listed = json!([{ "type": "text", "text": "Listed." }]);
        model_says(chain, listed, "end_turn");
        assert_rests(chain, thread);
        assert!(works(chain).is_empty());
        assert_eq!(stands(chain, thread).asking, Asking::Idle);
    }
}

#[test]
fn an_agent_works_on_while_a_command_its_turn_left_runs_and_is_said_to_do_that() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it and list", Some(WINDOW));
    let at_work = || -> Vec<u64> {
        let works = works(chain).into_iter();
        works.map(|work| work.conversation).collect()
    };
    let says = || -> Vec<(u64, String)> {
        let turns = turns_now(chain, thread).into_iter();
        turns.map(|turn| (turn.tools, turn.latest)).collect()
    };
    chain.at(3, 0);
    let uses = json!([
        tool_use("b1", "bash", bash()),
        tool_use("l1", "network_accounts", json!({}))
    ]);
    model_says(chain, uses, "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "b1");
    let_call_run(chain, "l1");
    let row = streams(chain);
    let [(tools, last)]: [(u64, String); 1] = says().try_into().unwrap();
    assert_eq!(tools, 2);
    assert_ne!(last, "bash", "the turn is at the call after it");
    let building = json!([{ "type": "text", "text": "It builds." }]);
    model_says(chain, building, "end_turn");
    assert_rests(chain, thread);
    assert_eq!(at_work(), [thread], "its command still runs");
    assert_eq!(stands(chain, thread).asking, Asking::Running);
    assert_eq!(
        says(),
        [(0, "using bash".to_owned())],
        "and that is what it does"
    );

    event(chain, &row, 0, ENDED);
    assert_eq!(at_work(), [thread], "its model hears the end");
    assert_ne!(stands(chain, thread).asking, Asking::Idle);
    assert!(says().is_empty(), "a new turn that has called nothing yet");
    let height = chain.env(harness()).height;
    chain.at(height + 1, 0);
    let green = json!([{ "type": "text", "text": "Green." }]);
    model_says(chain, green, "end_turn");
    assert_rests(chain, thread);
    assert!(at_work().is_empty());
    let row = stands(chain, thread);
    assert_eq!((row.asking, row.waiting), (Asking::Idle, None));
}

#[test]
fn an_agent_whose_work_is_under_way_elsewhere_is_not_at_work() {
    let world = super::under_way::yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me", Some(WINDOW));
    turn(
        chain,
        3,
        &[("w1", "network_call", super::under_way::lay("Ark"))],
    );
    super::under_way::rests(&world, 5);
    assert_rests(chain, thread);
    assert!(works(chain).is_empty());
    let row = stands(chain, thread);
    assert_eq!(row.asking, Asking::Idle);
    assert!(row.waiting.is_some(), "a place says what it waits on");
}
