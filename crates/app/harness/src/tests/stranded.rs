//! Cut-off calls recover independently of the conversation model retry allowance.
use programs::Programs;

use super::network::{pods_get, served};
use super::*;
use crate::schema::tests::{listed, module, packed};
use crate::wire::tests::{TEXT, events};

pub(super) const PODS: &str = "pods";
const AGAIN: &str = "It may have run: check, and run it again if it is still needed";

pub(super) fn listed_world() -> World {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    listed(&world.chain, &codes(b"1"));
    served(&world.chain);
    world
}

fn codes(build: &[u8]) -> [(&'static str, Vec<u8>); 4] {
    [
        (
            files::PROGRAM,
            crate::schema::tests::tooled::<files::Files>(),
        ),
        (PROGRAM, module(&[("ducktape.build", build)])),
        (egress::PROGRAM, packed::<Egress>()),
        ("valset", module(&[])),
    ]
}

pub(super) fn updated(chain: &MockChain, at: u64) {
    chain.at(at, 0);
    lands(chain, &codes(b"2"));
}

fn turn(chain: &MockChain, height: u64, call: &str, tool: &str, input: Value) {
    chain.at(height, 0);
    model_says(chain, json!([tool_use(call, tool, input)]), "tool_use");
    chain.at(height + 1, 0);
    let_call_run(chain, call);
}

fn state(chain: &MockChain, thread: u64, call: &str) -> CallState {
    let asked = Query::Calls {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Calls(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let row = page.items.into_iter().find(|row| row.id == call);
    row.expect("the call is placed").state
}

fn results(chain: &MockChain, thread: u64, call: &str) -> usize {
    let of_call = |body: &Body| matches!(body, Body::Result { call: done, .. } | Body::Arrived { call: done, .. } if done == call);
    let bodies = frames(chain, thread).into_iter().chain(held(chain, thread));
    bodies.filter(of_call).count()
}

fn pods_request(chain: &MockChain) -> RequestRow {
    let [row]: [RequestRow; 1] = assigned(chain, PODS).try_into().unwrap();
    row
}

fn sent(chain: &MockChain) -> String {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    provider_body(chain, &request)["messages"].to_string()
}

fn told(chain: &MockChain, thread: u64) -> Vec<String> {
    let bodies = frames(chain, thread).into_iter().chain(held(chain, thread));
    bodies
        .filter_map(|body| match body {
            body @ Body::Harness { .. } => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn event(chain: &MockChain, row: &RequestRow, seq: u64, data: &str) {
    let event = egress::Event {
        id: row.id,
        seq,
        data: data.as_bytes().to_vec(),
    };
    let op = egress::Op::Events(vec![event]);
    chain.submit(signed(&NODE), egress::PROGRAM, &op).unwrap();
}

#[test]
fn a_network_call_held_for_a_thousand_blocks_still_gets_its_answer() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "list the pods", Some(WINDOW));
    turn(chain, 3, "n1", "network_call", pods_get("/v1/pods"));
    let request = pods_request(chain);
    chain.at(1_004, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert_eq!(state(chain, thread, "n1"), CallState::Writing);
    assert_eq!(results(chain, thread, "n1"), 0);
    assert_eq!(pods_request(chain).id, request.id, "it is sent once");
    let listed = json!({ "pods": ["duckpond-7"] });
    answer(chain, &request, Answer::Output(response(200, listed)));
    let (text, failed) = result_of(chain, thread, "n1");
    assert!(!failed, "{text}");
    assert!(text.contains("duckpond-7"), "{text}");
    chain.at(1_006, 0);
    assert!(sent(chain).contains("duckpond-7"));
}

#[test]
fn a_call_whose_answer_harness_cannot_take_in_fails_and_says_that_it_may_have_run() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "list the pods", Some(WINDOW));
    turn(chain, 3, "n1", "network_call", pods_get("/v1/pods"));
    let request = pods_request(chain);
    let why = super::own_runs::WHY;
    chain.runs_out(PROGRAM, Error::new(abi::reason::EXHAUSTED, why));
    let listed = json!({ "pods": ["duckpond-7"] });
    answer(chain, &request, Answer::Output(response(200, listed)));
    let (text, failed) = result_of(chain, thread, "n1");
    assert!(failed && text.contains(why), "{text}");
    assert!(text.contains("may have run"), "{text}");
    assert!(sent(chain).contains(why), "the model hears it");
}

const RUN_FILE: &str = "/home/Scout/tools/run.toml";
const RUN: &str = r#"name = "run"
description = "Run a command in the pod."

[input]
command = { type = "array", description = "the command and its arguments" }

[[step]]
service = "pods"
target = "/v1/pods/duckpond-7/exec"
body = { command = "$command" }
as = "ran"
"#;

const STREAM: &str = r#"name = "stream"
description = "Run a command in the pod, waking the conversation when it ends."

[input]
command = { type = "array", description = "the command and its arguments" }

[[step]]
service = "pods"
target = "/v1/pods/duckpond-7/exec"
body = { command = "$command" }
stream = true
"#;

fn sent_unheld(chain: &MockChain, thread: u64, call: &str) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let sent = (thread, call.to_owned(), crate::let_go::OWN);
    assert!(crate::under_way::SENT.has(&ctx, &sent));
    crate::under_way::SENT.remove(&ctx, &sent);
}

pub(super) fn tooled() -> World {
    let world = listed_world();
    for (name, text) in [("run", RUN), ("stream", STREAM)] {
        commit(
            &world.chain,
            ADA,
            &format!("/home/Scout/tools/{name}.toml"),
            text,
        );
    }
    world
}

// the `run` tool described anew, in a file that members read outside the block alone
pub(super) fn run_file_moves_on(chain: &MockChain, does: &str) {
    let text = RUN.replace("Run a command in the pod.", does);
    commit(chain, ADA, RUN_FILE, &text);
    chain.stow_away(&super::copies::chunk(text.as_bytes()));
}

#[test]
fn an_exec_an_update_cut_off_fails_once_a_resume_comes_and_is_not_run_again() {
    let world = tooled();
    let chain = &world.chain;
    let thread = world.opened("m1", "deploy it", Some(WINDOW));
    let input = json!({ "command": ["make", "deploy"] });
    turn(chain, 3, "x1", "run", input);
    assert_eq!(state(chain, thread, "x1"), CallState::Writing);
    let request = pods_request(chain);
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    updated(chain, 6);
    sent_unheld(chain, thread, "x1");
    chain.cancel_parked(PROGRAM);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);

    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let (text, failed) = result_of(chain, thread, "x1");
    assert!(failed, "{text}");
    let why = format!(
        "harness was updated while this call awaited the answer to what it sent at block {}",
        request.made
    );
    assert!(text.contains(&why), "{text}");
    assert!(text.ends_with(AGAIN), "{text}");
    let messages = sent(chain);
    assert!(messages.contains(&why), "{messages}");
    assert!(messages.contains("deploy it"), "the history is kept");
    assert_eq!(pods_request(chain).id, request.id, "nothing is sent again");

    chain.at(1_000, 0);
    assert_eq!(
        results(chain, thread, "x1"),
        1,
        "harness's own wake adds nothing"
    );
    assert_eq!(pods_request(chain).id, request.id, "nothing is sent again");
}

#[test]
fn an_answer_after_its_call_was_reported_lost_is_a_notice_and_no_second_result() {
    let world = tooled();
    let chain = &world.chain;
    let thread = world.opened("m1", "deploy it", Some(WINDOW));
    let input = json!({ "command": ["make", "deploy"] });
    turn(chain, 3, "x1", "run", input);
    let request = pods_request(chain);
    updated(chain, 6);
    sent_unheld(chain, thread, "x1");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert!(result_of(chain, thread, "x1").1, "reported lost");

    let out = json!({ "exit_code": 0, "stdout": "deployed", "stderr": "" });
    answer(chain, &request, Answer::Output(response(200, out)));
    assert_eq!(results(chain, thread, "x1"), 1);
    let notices = notices(chain, thread);
    let late = notices.last().unwrap();
    let after = "call x1 was answered after harness reported its answer lost";
    assert!(late.starts_with(after), "{late}");
    assert!(late.contains("deployed"), "{late}");
}

fn streaming(world: &World) -> (u64, RequestRow) {
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    let input = json!({ "command": ["cargo", "test"] });
    turn(chain, 3, "s1", "stream", input);
    let (streams, failed) = result_of(chain, thread, "s1");
    assert!(
        !failed && streams.contains("\"streaming\":true"),
        "{streams}"
    );
    assert!(called(chain).is_empty(), "the turn rests on its stream");
    chain.at(6, 2000);
    chain.at(7, 3000);
    (thread, pods_request(chain))
}

#[test]
fn a_streamed_exec_still_wakes_its_conversation_once_after_an_update() {
    let world = tooled();
    let chain = &world.chain;
    let (thread, row) = streaming(&world);
    updated(chain, 8);
    chain.cancel_parked(PROGRAM);
    let ended = r#"event: ended
data: {"exit_code": 0, "stdout": "test result: ok", "stderr": ""}"#;
    event(chain, &row, 0, ended);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    let from = "harness call tool=stream call=s1 about=\"pods /v1/pods/duckpond-7/exec\" ended\n";
    assert!(woke.starts_with(from), "{woke}");
    chain.at(9, 0);
    let done = json!([{ "type": "text", "text": "green" }]);
    model_says(chain, done, "end_turn");

    chain.at(1_000, 0);
    assert_eq!(told(chain, thread).len(), 1, "it wakes once");
    assert!(called(chain).is_empty());
}

pub(super) fn resumed(chain: &MockChain, thread: u64) {
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
}

fn stream_breaks(chain: &MockChain, row: &RequestRow) {
    let cut = egress::StreamEnd::Cut {
        reason: "stream_broken".into(),
    };
    let end = egress::Op::EndStream {
        id: row.id,
        events: 1,
        end: cut,
    };
    chain.submit(signed(&NODE), egress::PROGRAM, &end).unwrap();
}

#[test]
fn a_stream_joined_again_after_an_update_wakes_its_conversation_once_with_its_end() {
    let world = tooled();
    let chain = &world.chain;
    let (thread, row) = streaming(&world);
    updated(chain, 8);
    chain.cancel_parked(PROGRAM);
    event(chain, &row, 0, "event: alive\ndata: {}");
    resumed(chain, thread);
    chain.at(1_000, 0);
    assert!(told(chain, thread).is_empty(), "egress still holds it");
    stream_breaks(chain, &row);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    let broke = "harness call tool=stream call=s1 about=\"pods /v1/pods/duckpond-7/exec\" broke-off running-on=pods\n";
    assert!(woke.starts_with(broke), "{woke}");
    chain.at(2_000, 0);
    assert_eq!(told(chain, thread).len(), 1, "it wakes once");
}

#[test]
fn a_stream_whose_end_no_run_heard_wakes_its_conversation_once_egress_no_longer_holds_it() {
    let world = tooled();
    let chain = &world.chain;
    let (thread, row) = streaming(&world);
    updated(chain, 8);
    chain.cancel_parked(PROGRAM);
    event(chain, &row, 0, "event: alive\ndata: {}");
    stream_breaks(chain, &row);
    assert!(told(chain, thread).is_empty(), "no run heard the end");
    resumed(chain, thread);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    let unheard = "harness call tool=stream call=s1 about=\"pods /v1/pods/duckpond-7/exec\" unheard why=cut running-on=pods";
    assert!(woke.starts_with(unheard), "{woke}");
    assert!(woke.contains("\nThis is not its result"), "{woke}");
    assert!(assigned(chain, PODS).is_empty(), "nothing runs again");
    chain.at(1_000, 0);
    assert_eq!(told(chain, thread).len(), 1, "it wakes once");
}

fn gathering(world: &World) -> (u64, RequestRow) {
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    let build = json!({ "tool": "stream", "input": { "command": ["cargo", "test"] } });
    turn(chain, 3, "g", "gather", json!({ "calls": [build] }));
    chain.at(5, 1000);
    let_call_run(chain, "g-gather-0");
    chain.at(6, 2000);
    chain.at(7, 3000);
    (thread, pods_request(chain))
}

#[test]
fn a_gather_an_update_finds_waiting_answers_once_with_how_its_stream_ended() {
    type Ends = fn(&MockChain, u64, &RequestRow);
    let passes: Ends = |chain, _, row| {
        let ended = "event: ended\ndata: {\"exit_code\": 0, \"stdout\": \"test result: ok\"}";
        event(chain, row, 0, ended);
    };
    let breaks_unheard: Ends = |chain, thread, row| {
        event(chain, row, 0, "event: alive\ndata: {}");
        stream_breaks(chain, row);
        resumed(chain, thread);
    };
    let was_being_let_go: Ends = |chain, thread, _| {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        crate::state::WATCHES.remove(&ctx, &1);
        resumed(chain, thread);
    };
    let ends = [
        (passes, "test result: ok"),
        (breaks_unheard, "unheard why=cut"),
        (
            was_being_let_go,
            "harness was updated as it let go of this stream",
        ),
    ];
    for (end, says) in ends {
        let world = tooled();
        let chain = &world.chain;
        let (thread, row) = gathering(&world);
        updated(chain, 8);
        chain.cancel_parked(PROGRAM);
        end(chain, thread, &row);
        let (text, _) = result_of(chain, thread, "g");
        assert!(text.contains(says), "{text}");
        assert!(
            told(chain, thread).is_empty(),
            "the gather's answer says it"
        );
        assert_eq!(thread_row(chain, thread).open_calls, 0);
        chain.at(1_000, 0);
        assert_eq!(called(chain).len(), 1, "it asks once");
    }
}

fn let_go(chain: &MockChain, of: Waited) -> Result<Vec<u8>, Error> {
    chain.submit(signed(ADA), PROGRAM, &Op::LetGo { of })
}

#[test]
fn a_stranger_lets_go_of_no_agents_stream_call_or_booked_run() {
    let refused = |chain: &MockChain, of: Waited| {
        let op = Op::LetGo { of };
        let refusal = chain.submit(signed(BO), PROGRAM, &op).unwrap_err();
        assert_eq!(refusal.code, code::UNAUTHORIZED, "{}", refusal.message);
    };
    let world = tooled();
    let (thread, _) = streaming(&world);
    refused(&world.chain, stream_of(&world.chain, thread, "s1"));
    assert_eq!(assigned(&world.chain, PODS).len(), 1, "it streams on");

    let world = tooled();
    let (call, _) = waiting_whole(&world);
    refused(&world.chain, call);
    assert_eq!(assigned(&world.chain, PODS).len(), 1, "it waits on");

    let world = tooled();
    let chain = &world.chain;
    world.opened("m1", "list the pods at 6", Some(WINDOW));
    let mut booked = pods_get("/v1/pods");
    booked["height"] = json!(6);
    turn(chain, 3, "b1", "schedule_run", booked);
    chain.at(7, 0);
    refused(
        chain,
        Waited::Run {
            entry: run_that_waits(chain),
        },
    );
    assert_eq!(assigned(chain, PODS).len(), 1, "it waits on");
}

fn run_that_waits(chain: &MockChain) -> u64 {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let asks = crate::let_go::RUN_ASKS.all(&ctx).unwrap();
    let [(entry, _)]: [(u64, ::program::ProgramId); 1] = asks.try_into().unwrap();
    entry
}

fn stream_of(chain: &MockChain, thread: u64, call: &str) -> Waited {
    let (streams, _) = result_of(chain, thread, call);
    let streams: Value = serde_json::from_str(&streams).unwrap();
    let watch = streams["watch"].as_u64().unwrap();
    Waited::Stream { watch }
}

#[test]
fn a_stream_its_computer_will_never_end_is_let_go() {
    let world = tooled();
    let chain = &world.chain;
    let (thread, _) = streaming(&world);
    let stream = stream_of(chain, thread, "s1");
    let stands = || super::under_way::stands(chain, thread).asking;
    assert_eq!(stands(), Asking::Running, "a place says it is at work");
    let_go(chain, stream.clone()).unwrap();
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(woke.contains("ended it by LetGo"), "{woke}");
    super::under_way::rests(&world, 8);
    assert_eq!(stands(), Asking::Idle, "nothing of it runs");
    assert!(
        assigned(chain, PODS).is_empty(),
        "egress lets the request go"
    );
    assert_eq!(let_go(chain, stream).unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn a_build_let_go_is_stopped_and_what_it_says_after_is_not_heard() {
    let world = super::service_tools::computed(listed_world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, "c1", "build", json!({ "command": ["true"] }));
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let_go(chain, stream_of(chain, thread, "c1")).unwrap();
    let [_accepted, woke]: [String; 2] = told(chain, thread).try_into().unwrap();
    assert!(woke.contains("ended it by LetGo"), "{woke}");
    let asked = compute::Query::Run { id: 1 };
    let run: compute::Reply = chain.query(compute::PROGRAM, &asked).unwrap();
    assert_eq!(run, compute::Reply::Run(None), "no node goes on with it");
    chain.at(8, 4000);
    assert_eq!(told(chain, thread).len(), 2, "what it says is not heard");
}

#[test]
fn an_ask_harness_waited_for_before_it_kept_whose_it_was_is_let_go_by_its_program() {
    let world = tooled();
    let chain = &world.chain;
    let (call, _) = waiting_whole(&world);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let own = (thread_of(&call), "x1".to_owned(), crate::let_go::OWN);
    let program = crate::let_go::CALL_ASKS.get(&ctx, &own).unwrap();
    crate::let_go::CALL_ASKS.remove(&ctx, &own);
    crate::let_go::CALLS_HELD.put(&ctx, &own, &crate::let_go::Holder::Egress);
    let next = crate::let_go::asked_of_page(&ctx, None, 64).unwrap();
    assert_eq!(next, None);
    assert_eq!(crate::let_go::CALL_ASKS.get(&ctx, &own).unwrap(), program);
    assert!(!crate::let_go::CALLS_HELD.has(&ctx, &own));
    let_go(chain, call).unwrap();
    assert!(assigned(chain, PODS).is_empty(), "egress lets it go");
}

fn waiting_whole(world: &World) -> (Waited, RequestRow) {
    let chain = &world.chain;
    let thread = world.opened("m1", "deploy it", Some(WINDOW));
    let input = json!({ "command": ["make", "deploy"] });
    turn(chain, 3, "x1", "run", input);
    let call = "x1".to_owned();
    (Waited::Call { thread, call }, pods_request(chain))
}

fn thread_of(waited: &Waited) -> u64 {
    let Waited::Call { thread, .. } = waited else {
        panic!("a call is waited on")
    };
    *thread
}

#[test]
fn a_call_answered_whole_is_let_go_where_its_request_waits_and_fails_saying_so() {
    let world = tooled();
    let chain = &world.chain;
    let (call, _) = waiting_whole(&world);
    let_go(chain, call.clone()).unwrap();
    assert!(
        assigned(chain, PODS).is_empty(),
        "egress lets the request go"
    );
    let (text, failed) = result_of(chain, thread_of(&call), "x1");
    assert!(failed, "{text}");
    assert!(text.contains("withdrew request"), "{text}");
    assert_eq!(let_go(chain, call).unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn a_call_sent_under_no_name_is_let_go_at_harness_and_its_late_answer_is_a_notice() {
    let world = tooled();
    let chain = &world.chain;
    let (call, request) = waiting_whole(&world);
    let thread = thread_of(&call);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let own = (thread, "x1".to_owned(), crate::let_go::OWN);
    crate::let_go::CALL_ASKS.remove(&ctx, &own);
    let_go(chain, call).unwrap();
    let (text, failed) = result_of(chain, thread, "x1");
    assert!(failed, "{text}");
    assert!(
        text.contains("harness waits for its answer no more"),
        "{text}"
    );
    chain.at(5, 0);
    let out = json!({ "exit_code": 0, "stdout": "deployed", "stderr": "" });
    answer(chain, &request, Answer::Output(response(200, out)));
    assert_eq!(results(chain, thread, "x1"), 1);
    let notices = notices(chain, thread);
    let late = notices.last().unwrap();
    assert!(late.starts_with("call x1 was answered after"), "{late}");
}

#[test]
fn a_booked_run_that_waits_on_its_request_is_let_go_and_says_so() {
    let world = tooled();
    let chain = &world.chain;
    let thread = world.opened("m1", "list the pods at 6", Some(WINDOW));
    let mut booked = pods_get("/v1/pods");
    booked["height"] = json!(6);
    turn(chain, 3, "b1", "schedule_run", booked);
    chain.at(7, 0);
    assert_eq!(assigned(chain, PODS).len(), 1);
    let entry = run_that_waits(chain);
    let_go(chain, Waited::Run { entry }).unwrap();
    assert!(assigned(chain, PODS).is_empty());
    let said = told(chain, thread).pop().unwrap();
    assert!(said.contains("withdrew request"), "{said}");
    let run = Waited::Run { entry };
    assert_eq!(let_go(chain, run).unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn a_stream_opened_by_the_code_that_paced_them_sends_the_body_it_kept() {
    let mut world = tooled();
    let thread = world.opened("m1", "build it", Some(WINDOW));
    super::own_runs::runs_come_a_block_later(&mut world);
    let chain = &world.chain;
    let input = json!({ "command": ["cargo", "test"] });
    turn(chain, 3, "s1", "stream", input);
    let Waited::Stream { watch } = stream_of(chain, thread, "s1") else {
        panic!("a stream is watched")
    };
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let kept = crate::retired::Heartbeat {
        height: 1,
        time: 0,
        body: Some(json!({ "command": ["kept"] }).to_string()),
    };
    crate::retired::HEARTBEATS.put(&ctx, &watch, &kept);
    chain.at(6, 0);
    let sent = provider_body(chain, &pods_request(chain));
    assert_eq!(sent, json!({ "command": ["kept"] }));
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(!crate::retired::HEARTBEATS.has(&ctx, &watch));
}

#[test]
fn a_watch_kept_before_its_stream_changed_shape_wakes_its_conversation_once_after_an_update() {
    let world = tooled();
    let chain = &world.chain;
    let (thread, _) = streaming(&world);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let watches = crate::state::WATCHES
        .0
        .scan(&ctx, ::program::Range::prefix(b"watched/"))
        .unwrap();
    let [(watch, row)]: [(u64, crate::recode::KeptWatching); 1] = watches.try_into().unwrap();
    let head = crate::state::WatchHead {
        thread: row.thread,
        agent: row.agent,
        call: row.call,
        tool: row.tool,
        about: row.about,
    };
    let mut before = borsh::to_vec(&head).unwrap();
    before.extend([0, 3, 0, 0, 0, 1, 2, 3]);
    crate::state::WATCHES.remove(&ctx, &watch);
    ctx.set(crate::state::CUT_WATCHES.key(&watch), before);
    updated(chain, 8);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    let unheard = "harness call tool=stream call=s1 about=\"pods /v1/pods/duckpond-7/exec\" unheard why=replaced\n";
    assert!(woke.starts_with(unheard), "{woke}");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(!crate::state::CUT_WATCHES.has(&ctx, &watch));
    chain.at(1_000, 0);
    assert_eq!(told(chain, thread).len(), 1, "it wakes once");
}

fn reply_streams(chain: &MockChain, request: &Called, fixture: &str) {
    for (seq, data) in (0u64..).zip(adapted::adapted(&events(fixture))) {
        let event = model::Event {
            id: request.id,
            seq,
            data,
        };
        let op = NodeSaid::Events(vec![event]);
        by_node(chain, op).unwrap();
    }
}

fn turns(chain: &MockChain, thread: u64) -> usize {
    let bodies = frames(chain, thread).into_iter();
    bodies
        .filter(|body| matches!(body, Body::Turn { .. }))
        .count()
}

fn partial(chain: &MockChain, thread: u64) -> Option<Partial> {
    let Reply::Partial(partial) = chain.query(PROGRAM, &Query::Partial { thread }).unwrap() else {
        panic!()
    };
    partial
}

fn wakes_of(chain: &MockChain, thread: u64) -> Vec<Wake> {
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!()
    };
    wakes
}

#[test]
fn a_reply_that_streams_whole_after_a_switch_is_recorded_as_it_ends() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    updated(chain, 3);
    chain.cancel_parked(PROGRAM);
    reply_streams(chain, &request, TEXT);
    assert_eq!(turns(chain, thread), 1, "its end records it");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    let open: Vec<u64> = called(chain).iter().map(|row| row.id).collect();
    assert!(
        !open.iter().any(|id| *id != request.id),
        "nothing is asked again: {open:?}"
    );
    chain.at(5, 0);
    assert_eq!(turns(chain, thread), 1, "the switch's wake adds nothing");
    assert!(called(chain).iter().all(|row| row.id == request.id));
}

#[test]
fn a_call_egress_no_longer_holds_is_asked_again_from_the_first_frame_after_a_switch() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    updated(chain, 3);
    chain.cancel_parked(PROGRAM);
    let failed = Answer::Failed("the node restarted".into());
    answer(chain, &request, failed);
    assert!(called(chain).is_empty(), "no run hears it");
    world.mention("m2", "still there?");
    let said = notices(chain, thread);
    let cut = "the model call made at block 2 was cut off: harness's code changed by block 3";
    assert!(said.iter().any(|text| text.starts_with(cut)), "{said:?}");
    chain.at(5, 0);
    let (asked, _) = open_request(chain);
    assert_eq!(
        asked.made, 4,
        "asked a block after the switch, not at egress's deadline"
    );
    let messages = sent(chain);
    assert!(messages.contains("still there?"), "{messages}");
}

#[test]
fn closing_a_conversation_whose_call_a_switch_cut_off_ends_its_turn_and_its_records() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    open_request(chain);
    updated(chain, 3);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let row = thread_row(chain, thread);
    assert_eq!((row.closed, row.asking), (true, Asking::Idle));
    let wakes = wakes_of(chain, thread);
    let held = |wake: &Wake| matches!(wake, Wake::Turn | Wake::Flight);
    assert!(!wakes.iter().any(held), "{wakes:?}");
    assert_eq!(partial(chain, thread), None);
    chain.at(6, 0);
    let its_own = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    let asked: Vec<_> = called(chain)
        .into_iter()
        .filter(|row| row.delivery == its_own)
        .map(|row| row.id)
        .collect();
    assert!(
        asked.is_empty(),
        "closing withdraws its call, and a closed conversation asks nothing: {asked:?}"
    );
}

#[test]
fn new_code_ends_the_turn_a_closed_conversation_lost_to_an_older_switch() {
    let world = listed_world();
    let chain = &world.chain;
    let stuck = world.opened("m1", "hello", Some(WINDOW));
    chain.cancel_parked(PROGRAM);
    let close = Op::Close { thread: stuck };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    let asking = thread_row(chain, stuck).asking;
    assert!(matches!(asking, Asking::Asked { .. }), "{asking:?}");
    updated(chain, 9);
    let fresh = world.mention("m2", "a fresh start");
    assert_ne!(fresh, stuck);
    picked_up(chain);
    let row = thread_row(chain, stuck);
    assert_eq!((row.closed, row.asking), (true, Asking::Idle));
    let wakes = wakes_of(chain, stuck);
    let held = |wake: &Wake| matches!(wake, Wake::Turn | Wake::Flight);
    assert!(!wakes.iter().any(held), "{wakes:?}");
    assert_eq!(partial(chain, stuck), None);
}

#[test]
fn a_closed_conversation_whose_call_was_cut_off_hands_what_it_never_answered_over() {
    let world = listed_world();
    let chain = &world.chain;
    let stuck = world.opened_owing("m1", "remember the deploy", Some(WINDOW));
    let close = Op::Close { thread: stuck };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    chain.cancel_parked(PROGRAM);
    updated(chain, 9);
    let fresh = world.mention("m2", "a fresh start");
    chain.at(11, 0);
    let told: Vec<String> = frames(chain, fresh)
        .into_iter()
        .chain(held(chain, fresh))
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect();
    let carried = format!(
        "heard owed=1 closed={stuck} by=\"account {}\" block=",
        world.ada
    );
    let handed = |text: &String| text.contains(&carried) && text.ends_with("remember the deploy");
    assert!(told.iter().any(handed), "{told:?}");
}

#[test]
fn an_acked_exec_an_update_cut_off_arrives_failed_as_new_input_and_is_not_run_again() {
    let world = tooled();
    let chain = &world.chain;
    let thread = world.opened("m1", "deploy it", Some(WINDOW));
    let input = json!({ "command": ["make", "deploy"] });
    turn(chain, 3, "x1", "run", input);
    let request = pods_request(chain);
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);

    updated(chain, 6);
    sent_unheld(chain, thread, "x1");
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let why = format!(
        "harness was updated while this call awaited the answer to what it sent at block {}",
        request.made
    );
    let messages = sent(chain);
    assert!(
        !messages.contains(Body::RECEIPT),
        "the failure answers the call in place: {messages}"
    );
    assert!(messages.contains(&why), "{messages}");
    assert!(messages.contains(AGAIN), "{messages}");
    assert_eq!(pods_request(chain).id, request.id, "nothing is sent again");
}

#[test]
fn exhaustion_allows_resume_to_recover_a_cut_off_tool_without_asking_the_model() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "list the pods", Some(WINDOW));
    turn(chain, 3, "n1", "network_call", pods_get("/v1/pods"));
    let request = pods_request(chain);
    world.mention("m2", "are the pods listed?");
    let mut height = 5;
    for failure in 1..=4 {
        chain.at(height, 0);
        let (model, _) = open_request(chain);
        answer(
            chain,
            &model,
            Answer::Failed("model transport unavailable".into()),
        );
        if failure < 4 {
            height += (1u64 << (failure - 1)) + 1;
        }
    }
    assert!(called(chain).is_empty());
    chain.cancel_parked(PROGRAM);
    updated(chain, height + 1);
    sent_unheld(chain, thread, "n1");
    chain
        .submit(signed(BO), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert!(
        called(chain).is_empty(),
        "a code swap cannot replenish exhaustion"
    );
    assert_eq!(pods_request(chain).id, request.id, "nothing is sent again");
    assert_eq!(results(chain, thread, "n1"), 1);
    assert!(result_of(chain, thread, "n1").1);
    assert!(called(chain).is_empty());
    assert!(matches!(
        state(chain, thread, "n1"),
        CallState::Done { failed: true, .. }
    ));
}

fn gathering_two(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "gather two requests", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "g",
            "gather",
            json!({"calls":[
                {"tool":"network_call","input":pods_get("/a")},
                {"tool":"network_call","input":pods_get("/b")}
            ]})
        )]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    chain.at(6, 0);
    thread
}

#[test]
fn letting_a_gather_go_ends_each_of_its_calls_that_waits() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = gathering_two(&world);
    let requests = assigned(chain, PODS);
    let kept = json!({ "kept": true });
    answer(chain, &requests[0], Answer::Output(response(200, kept)));
    let call = "g".to_owned();
    let_go(chain, Waited::Call { thread, call }).unwrap();
    assert!(assigned(chain, PODS).is_empty());
    let (text, _) = result_of(chain, thread, "g");
    let output: Value = serde_json::from_str(&text).unwrap();
    let [answered, ended]: [Value; 2] = (output["results"].as_array().unwrap().clone())
        .try_into()
        .unwrap();
    assert_eq!(answered["failed"], false, "{text}");
    assert_eq!(ended["failed"], true, "{text}");
}

#[test]
fn a_gather_an_update_cut_off_still_gets_each_of_its_answers_and_sends_nothing_again() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = gathering_two(&world);
    let requests = assigned(chain, PODS);
    assert_eq!(requests.len(), 2);
    updated(chain, 7);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    chain.at(8, 0);
    assert_eq!(results(chain, thread, "g"), 0);
    for request in requests {
        let listed = response(200, json!({ "pods": [] }));
        answer(chain, &request, Answer::Output(listed));
    }
    chain.at(9, 0);
    chain.at(10, 0);
    let (text, failed) = result_of(chain, thread, "g");
    assert!(!failed, "{text}");
    let output: Value = serde_json::from_str(&text).unwrap();
    for result in output["results"].as_array().unwrap() {
        assert_eq!(result["failed"], false, "{result}");
    }
    assert_eq!(results(chain, thread, "g"), 1);
    assert!(assigned(chain, PODS).is_empty());
}

#[test]
fn gathered_lost_writes_complete_one_parent_without_replaying_children() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = gathering_two(&world);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let requests = assigned(chain, PODS);
    assert_eq!(requests.len(), 2);
    updated(chain, 7);
    sent_unheld(chain, thread, "g-gather-0");
    sent_unheld(chain, thread, "g-gather-1");
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let (text, failed) = result_of(chain, thread, "g");
    assert!(failed, "{text}");
    let output: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(output["results"].as_array().unwrap().len(), 2);
    for result in output["results"].as_array().unwrap() {
        assert_eq!(result["failed"], true);
        assert!(result["text"].as_str().unwrap().contains(AGAIN));
    }
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert_eq!(results(chain, thread, "g"), 1);
    let remaining: Vec<_> = assigned(chain, PODS)
        .into_iter()
        .map(|request| request.id)
        .collect();
    assert_eq!(
        remaining,
        requests
            .iter()
            .map(|request| request.id)
            .collect::<Vec<_>>()
    );
    chain.at(8, 0);
    for request in requests {
        answer(
            chain,
            &request,
            Answer::Output(response(200, json!({"late":true}))),
        );
    }
    assert_eq!(results(chain, thread, "g"), 1);
    assert!(
        !frames(chain, thread)
            .into_iter()
            .chain(held(chain, thread))
            .any(
                |body| matches!(body, Body::Arrived { call, .. } if call.starts_with("g-gather-"))
            )
    );
    assert!(assigned(chain, PODS).is_empty());
}

#[test]
fn a_lost_gather_projection_preserves_completed_outcomes_and_ignores_its_late_read() {
    let world = listed_world();
    let chain = &world.chain;
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "gather a read", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "g",
            "gather",
            json!({"calls":[
                {"tool":"files_grep","input":{"prefix":"/shared/stack/","pattern":"needle"}},
                {"tool":"missing_tool","input":{}}
            ]})
        )]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let (read, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g-gather-0"))
        .unwrap();
    chain.at(6, 0);
    chain.answer_read(read).unwrap();
    chain.ready_read(read).unwrap();
    let (projection, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g"))
        .unwrap();
    chain.at(7, 0);
    chain.answer_read(projection).unwrap();
    updated(chain, 8);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let (text, failed) = result_of(chain, thread, "g");
    assert!(failed);
    let output: Value = serde_json::from_str(&text).unwrap();
    assert!(output["error"].as_str().unwrap().contains(AGAIN));
    assert_eq!(output["results"][0]["failed"], false);
    assert!(output["results"][0]["blob"]["sha256"].is_string());
    assert_eq!(output["results"][1]["failed"], true);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert_eq!(results(chain, thread, "g"), 1);
    chain.at(9, 0);
    chain.ready_read(projection).unwrap();
    assert_eq!(results(chain, thread, "g"), 1);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_closed_idle_conversation_s_call_an_update_cut_off_is_settled_after_the_whole_read() {
    let world = listed_world();
    let chain = &world.chain;
    let stuck = world.opened("m1", "read it later", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "frame": 99, "detach": true });
    model_says(
        chain,
        json!([tool_use("r1", "thread_read", input)]),
        "tool_use",
    );
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    assert_eq!(thread_row(chain, stuck).asking, Asking::Idle);
    assert_eq!(state(chain, stuck, "r1"), CallState::Relaying);
    let close = Op::Close { thread: stuck };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    chain.cancel_parked(PROGRAM);
    updated(chain, 6);
    world.mention("m2", "a fresh start");
    for height in 7..=9 {
        chain.at(height, 0);
        let_call_run(chain, "r1");
    }
    let after = state(chain, stuck, "r1");
    let settled = matches!(after, CallState::Done { .. });
    assert!(settled, "{after:?}");
    assert_eq!(thread_row(chain, stuck).open_calls, 0);
}

#[test]
fn a_compute_run_whose_listening_run_an_update_cut_off_still_wakes_with_its_end() {
    let world = super::service_tools::computed(listed_world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, "c1", "build", json!({ "command": ["true"] }));
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    super::service_tools::filled(chain);
    chain.at(8, 4000);
    lands(chain, &codes(b"2"));
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    assert_eq!(
        told(chain, thread),
        [super::service_tools::ACCEPTED],
        "compute still holds the run"
    );
    chain.at(9, 5000);
    let kept = compute::KeptFiles {
        outcome: compute::Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: "ok".into(),
        files: Vec::new(),
        outputs: Vec::new(),
    };
    let ended = compute::Op::KeptFiles {
        id: 1,
        events: 0,
        kept,
    };
    super::service_tools::as_compute(chain, &ended);
    let [accepted, woke]: [String; 2] = told(chain, thread).try_into().unwrap();
    assert_eq!(accepted, super::service_tools::ACCEPTED);
    let from = "harness call tool=build call=c1 about=\"compute run\" ended\n";
    assert!(woke.starts_with(from), "{woke}");
}

#[test]
fn a_compute_watch_kept_while_its_want_named_owners_reads_as_its_labels_and_recodes_in_place() {
    let world = tooled();
    let chain = &world.chain;
    streaming(&world);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let watches = crate::state::WATCHES
        .0
        .scan(&ctx, ::program::Range::prefix(b"watched/"))
        .unwrap();
    let [(watch, row)]: [(u64, crate::recode::KeptWatching); 1] = watches.try_into().unwrap();
    let old = crate::recode::KeptWatching {
        thread: row.thread,
        agent: row.agent,
        call: row.call,
        tool: row.tool,
        about: row.about,
        request: crate::recode::KeptStreamed::Compute {
            body: vec![1, 2, 3],
            want: crate::recode::OwnersWant {
                labels: vec!["pods".into()],
                owners: Some(150),
            },
            keep: "/shared/jobs/kept".into(),
            every: Some(4),
        },
    };
    ctx.set(
        crate::state::WATCHES.0.key(&watch),
        borsh::to_vec(&old).unwrap(),
    );
    let today = crate::state::Streamed::Run {
        job: vec![1, 2, 3],
        labels: vec!["pods".into()],
        keep: "/shared/jobs/kept".into(),
    };
    let read = crate::state::WATCHES.get(&ctx, &watch).unwrap().unwrap();
    assert_eq!(read.request, today, "the kept row reads as today's want");
    assert_eq!(crate::recode::recode_page(&ctx, None, 10).unwrap(), None);
    let stored = ctx.get(crate::state::WATCHES.0.key(&watch)).unwrap();
    let stored: crate::recode::KeptWatching = borsh::from_slice(&stored).unwrap();
    assert!(
        matches!(stored.request, crate::recode::KeptStreamed::Labelled { .. }),
        "{stored:?}"
    );
    let read = crate::state::WATCHES.get(&ctx, &watch).unwrap().unwrap();
    assert_eq!(read.request, today, "the recoded row reads the same");
}
