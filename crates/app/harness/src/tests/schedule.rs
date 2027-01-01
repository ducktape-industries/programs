use ::program::schema::interface;
use harness_contract::post_input::message_id;
use programs::Programs;

use super::network::{
    Unsaid, head, http_answer, notes, pods_answer, pods_get, reads_as_nothing_more_than, served,
};
use super::*;
use crate::schema::tests::{code_with, listed, module, packed, tooled};

pub(super) fn schemed() -> World {
    schemed_with(tooled::<files::Files>())
}

fn schemed_with(files_code: Vec<u8>) -> World {
    seated_with(PROGRAM, files_code, Vec::new())
}

pub(super) fn schemed_beside(others: Vec<(&'static str, Vec<u8>)>) -> World {
    seated_with(PROGRAM, tooled::<files::Files>(), others)
}

pub(super) fn schemed_as(id: &str) -> World {
    seated_with(id, tooled::<files::Files>(), Vec::new())
}

/// One that links to others, so a link says which network it is of.
pub(super) fn schemed_and_linked() -> World {
    let mut world = super::buried::linked();
    codes_listed(&mut world, PROGRAM, tooled::<files::Files>(), Vec::new());
    world
}

fn seated_with(id: &str, files_code: Vec<u8>, others: Vec<(&'static str, Vec<u8>)>) -> World {
    let mut world = world_as(id);
    codes_listed(&mut world, id, files_code, others);
    world
}

pub(super) fn codes_listed(
    world: &mut World,
    id: &str,
    files_code: Vec<u8>,
    others: Vec<(&'static str, Vec<u8>)>,
) {
    world.chain.seat::<Programs>(programs::PROGRAM);
    let mut codes = vec![
        (chat::PROGRAM, tooled::<chat::Chat>()),
        (
            ::conversations::PROGRAM,
            packed::<::conversations::Conversations>(),
        ),
        (files::PROGRAM, files_code),
        (id, packed::<Harness>()),
        (scheduler::PROGRAM, packed::<scheduler::Scheduler>()),
        (egress::PROGRAM, packed::<Egress>()),
        (attribution::PROGRAM, packed::<attribution::Attribution>()),
        (awaits::PROGRAM, packed::<awaits::Awaits>()),
        (forge::PROGRAM, tooled::<forge::Forge>()),
        ("valset", module(&[])),
    ];
    codes.extend(others);
    listed(&world.chain, &codes);
}

pub(super) fn turn(world: &World, at: u64, calls: &[(&str, &str, Value)]) {
    turn_timed(world, at, world.chain.env(PROGRAM).time, calls);
}

pub(super) fn turn_timed(world: &World, at: u64, time: u64, calls: &[(&str, &str, Value)]) {
    let chain = &world.chain;
    chain.at(at, time);
    let uses: Vec<Value> = calls
        .iter()
        .map(|(id, tool, input)| tool_use(id, tool, input.clone()))
        .collect();
    model_says(chain, Value::Array(uses), "tool_use");
    chain.at(at + 1, time);
    for (id, _, _) in calls {
        let_call_run(chain, id);
    }
}

pub(super) fn answered(chain: &MockChain, thread: u64, call: &str) -> Value {
    let (text, failed) = result_of(chain, thread, call);
    assert!(!failed, "{call}: {text}");
    serde_json::from_str(&text).unwrap()
}

pub(super) fn succeeded(chain: &MockChain, thread: u64, call: &str) {
    let (text, failed) = result_of(chain, thread, call);
    assert!(!failed, "{call}: {text}");
}

pub(super) fn quiet(chain: &MockChain, thread: u64, call: &str) {
    assert_eq!(
        result_of(chain, thread, call),
        (crate::tools::NIL_ANSWER.to_owned(), false),
        "{call}"
    );
}

pub(super) fn refused(chain: &MockChain, thread: u64, call: &str) -> String {
    let (text, failed) = result_of(chain, thread, call);
    assert!(failed, "{call}: {text}");
    text
}

pub(super) fn book(height: u64, channel: &str, id: &str) -> Value {
    let post = json!({ "post": {
        "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": channel }, "anchor": [] },
        "message_id": id,
        "blocks": [{ "paragraph": [{ "text": "wake up", "marks": [] }] }],
        "in_timeline": false,
    } });
    json!({ "height": height, "program": ::conversations::PROGRAM, "op": post })
}

pub(super) fn entry_of(chain: &MockChain, thread: u64, call: &str) -> u64 {
    answered(chain, thread, call)["entry"].as_u64().unwrap()
}

fn author(chain: &MockChain, id: &str) -> Option<Principal> {
    let asked = ::conversations::Query::MessageById {
        message_id: id.into(),
    };
    let ::conversations::Reply::Message(found) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("chat answers a message")
    };
    found.map(|row| row.author)
}

pub(super) fn booking(chain: &MockChain, entry: u64) -> Option<Booking> {
    let Reply::Booking(found) = chain.query(&harness(), &Query::Booking { entry }).unwrap() else {
        panic!("harness answers a booking")
    };
    found
}

fn reports(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body @ Body::Harness { .. } => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn due(chain: &MockChain, height: u64) -> Vec<u64> {
    let asked = scheduler::Query::Due {
        height,
        after: None,
        limit: None,
    };
    let scheduler::Reply::Due { entries, .. } = chain.query(scheduler::PROGRAM, &asked).unwrap()
    else {
        panic!("the scheduler answers what is due")
    };
    entries.into_iter().map(|entry| entry.id).collect()
}

fn said(chain: &MockChain, at: u64, text: &str) {
    chain.at(at, 0);
    let words = json!([{ "type": "text", "text": text }]);
    model_says(chain, words, "end_turn");
}

#[test]
fn a_booked_run_posts_as_the_agent_at_its_block_and_wakes_its_conversation() {
    booked_run_posts_as_the_agent(schemed());
}

#[test]
fn a_booked_run_posts_as_the_agent_under_any_id_harness_is_seated_at() {
    booked_run_posts_as_the_agent(schemed_as(ELSEWHERE));
}

fn booked_run_posts_as_the_agent(world: World) {
    let chain = &world.chain;
    let thread = world.opened("m1", "wake yourself at block 10", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(10, "general", "wake"))],
    );
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");
    let waiting = booking(chain, entry).expect("the run is booked");
    assert_eq!(
        (waiting.agent, waiting.thread, waiting.height),
        (world.agent, Some(thread), 10)
    );
    assert_eq!(waiting.ran, None);
    assert_eq!(author(chain, "wake"), None, "nothing runs before its block");

    chain.at(11, 0);
    let agent = Principal::Account(world.agent);
    assert_eq!(author(chain, "wake"), Some(agent), "it posts as the agent");
    let ran = booking(chain, entry).unwrap().ran.expect("the run ran");
    assert!(!ran.failed, "{}", ran.text);
    let [report] = reports(chain, thread).try_into().expect("one report");
    assert!(report.starts_with("harness run entry="), "{report}");
    assert!(report.contains(" answered\n"), "{report}");
    assert_eq!(called(chain).len(), 1, "the report asks the model");
}

#[test]
fn a_booked_message_is_posted_at_its_block_and_lists_as_an_op_an_agent_could_send() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "remind us at block 10", Some(WINDOW));
    let post = json!({ "at": room_at("general"), "text": "The doors are open." });
    let of_post = json!({ "height": 10, "post": post });
    let mut two_things = book(10, "general", "wake");
    two_things["post"] = post;
    turn(
        &world,
        3,
        &[
            ("b1", "schedule_run", of_post),
            ("b2", "schedule_run", two_things),
            ("b3", "schedule_run", json!({ "height": 10 })),
        ],
    );
    for call in ["b2", "b3"] {
        let said = refused(chain, thread, call);
        assert!(said.contains("a run does one thing"), "{said}");
    }
    let entry = entry_of(chain, thread, "b1");
    let id = format!("{}-booked", message_id(thread, "b1"));
    assert_eq!(
        author(chain, &id),
        None,
        "nothing is posted before its block"
    );

    turn(&world, 5, &[("l1", "schedule_list", json!({}))]);
    let listed = answered(chain, thread, "l1");
    let shown = listed.to_string();
    assert!(shown.contains("The doors are open."), "{shown}");
    assert!(shown.contains(&id), "{shown}");

    chain.at(11, 0);
    assert_eq!(author(chain, &id), Some(Principal::Account(world.agent)));
    let ran = booking(chain, entry).unwrap().ran.expect("the run ran");
    assert!(!ran.failed, "{}", ran.text);
}

pub(super) fn at(height: u64, mut run: Value) -> Value {
    run["height"] = json!(height);
    run
}

fn answer_of(chain: &MockChain, thread: u64, program: &str, entry: u64) -> Value {
    let ran = booking(chain, entry).unwrap().ran.expect("the run ran");
    assert!(!ran.failed, "{}", ran.text);
    let [report] = reports(chain, thread).try_into().expect("one report");
    let told = format!("target={program} answered\n{}", ran.text);
    assert!(report.ends_with(&told), "{report}");
    serde_json::from_str(&ran.text).unwrap()
}

fn committed_at_10(world: &World) -> (u64, u64) {
    let chain = &world.chain;
    let thread = world.opened("m1", "commit notes at block 10", Some(WINDOW));
    turn(world, 3, &[("b1", "schedule_run", at(10, notes(chain)))]);
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");
    chain.at(11, 0);
    (thread, entry)
}

#[test]
fn a_booked_op_answers_in_the_type_its_programs_schema_names_and_lists_so() {
    let world = schemed();
    let chain = &world.chain;
    let (thread, entry) = committed_at_10(&world);
    let answer = answer_of(chain, thread, files::PROGRAM, entry);
    let kept = json!({ "sha256": abi::hex(head(chain).digest()) });
    assert_eq!(answer, json!({ "ok": true, "returned": kept }));

    turn(&world, 13, &[("l1", "schedule_list", json!({}))]);
    let listed = answered(chain, thread, "l1");
    let ran = &listed["runs"][0]["ran"];
    assert_eq!((&ran["failed"], &ran["text"]), (&json!(false), &answer));
}

#[test]
fn a_booked_op_its_schema_names_no_return_for_answers_why_with_its_length_and_sha256() {
    let world = schemed_with(code_with(&interface::<Unsaid>()));
    let chain = &world.chain;
    let (thread, entry) = committed_at_10(&world);
    let answer = answer_of(chain, thread, files::PROGRAM, entry);
    reads_as_nothing_more_than(&answer, &abi::encode(&head(chain)));
    let unread = answer["unread"].as_str().unwrap();
    let why = "names no type for what its op commit returns";
    assert!(unread.contains(why), "{unread}");
}

#[test]
fn a_booked_http_request_answers_its_status_headers_and_body() {
    let world = schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "check the pod at block 10", Some(WINDOW));
    let check = at(10, pods_get("/v1/pods/p"));
    turn(&world, 3, &[("b1", "schedule_run", check)]);
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");
    chain.at(11, 0);
    let waiting = booking(chain, entry).unwrap();
    assert_eq!(waiting.ran, None, "it waits for its answer");

    chain.at(12, 0);
    let pod = br#"{"pod": {"name": "p"}}"#;
    let ok = http_answer(200, "application/json", pod);
    pods_answer(chain, "/v1/pods/p", ok);
    assert_eq!(
        answer_of(chain, thread, egress::PROGRAM, entry),
        json!({
            "ok": true,
            "status": 200,
            "headers": [["content-type", "application/json"]],
            "body": { "pod": { "name": "p" } },
            "body_as": "json",
        })
    );
}

#[test]
fn a_booked_run_refused_after_it_sent_its_op_says_that_it_may_have_run() {
    let world = schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "check the pod at block 10", Some(WINDOW));
    let check = at(10, pods_get("/v1/pods/p"));
    turn(&world, 3, &[("b1", "schedule_run", check)]);
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");
    chain.at(11, 0);
    let why = super::own_runs::WHY;
    chain.runs_out(PROGRAM, Error::new(abi::reason::EXHAUSTED, why));
    pods_answer(chain, "/v1/pods/p", http_answer(200, "text/plain", b"up"));
    let ran = booking(chain, entry).unwrap().ran.expect("the run ended");
    assert!(ran.failed && ran.text.contains(why), "{}", ran.text);
    assert!(ran.text.contains("may have run"), "{}", ran.text);
    assert_eq!(reports(chain, thread).len(), 1);
}

#[test]
fn the_agent_lists_its_runs_and_cancels_one_before_it_runs() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book two runs", Some(WINDOW));
    let runs = [
        ("b1", "schedule_run", book(20, "general", "one")),
        ("b2", "schedule_run", book(20, "general", "two")),
    ];
    turn(&world, 3, &runs);
    let (one, two) = (entry_of(chain, thread, "b1"), entry_of(chain, thread, "b2"));
    turn(&world, 5, &[("l1", "schedule_list", json!({}))]);
    let listed = answered(chain, thread, "l1");
    let rows = listed["runs"].as_array().unwrap();
    let entries: Vec<u64> = rows
        .iter()
        .map(|row| row["entry"].as_u64().unwrap())
        .collect();
    assert_eq!(entries, [one.max(two), one.min(two)], "newest first");
    let first = &rows[0];
    assert_eq!(first["op"]["post"]["at"]["resource"]["id"], "general");
    assert_eq!(
        (&first["height"], &first["ran"]),
        (&json!(20), &Value::Null)
    );

    turn(
        &world,
        7,
        &[("c1", "schedule_cancel", json!({ "entry": two }))],
    );
    quiet(chain, thread, "c1");
    assert_eq!(booking(chain, two), None);
    assert_eq!(due(chain, 20), [one]);
    let asked = Query::Bookings {
        agent: world.agent,
        page: PageRequest::every(),
    };
    let Reply::Bookings(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers bookings")
    };
    let kept: Vec<u64> = page.items.iter().map(|booked| booked.entry).collect();
    assert_eq!(kept, [one]);

    chain.at(21, 0);
    let agent = Principal::Account(world.agent);
    assert_eq!(author(chain, "one"), Some(agent));
    assert_eq!(author(chain, "two"), None, "a cancelled run never runs");
}

#[test]
fn a_raw_schedule_or_cancel_sent_through_harness_is_refused_and_books_nothing() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "schedule it raw", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(30, "general", "kept"))],
    );
    let kept = entry_of(chain, thread, "b1");
    let raw = |op: Value| json!({ "program": "scheduler", "op": op });
    let schedule = json!({ "schedule": { "height": 40, "target": chat::PROGRAM, "payload": "" } });
    let calls = [
        ("r_schedule", "network_call", raw(schedule)),
        (
            "r_cancel",
            "network_call",
            raw(json!({ "cancel": { "entry": kept } })),
        ),
    ];
    turn(&world, 5, &calls);
    for call in ["r_schedule", "r_cancel"] {
        let text = refused(chain, thread, call);
        assert!(text.starts_with(code::UNAUTHORIZED), "{text}");
    }
    assert!(due(chain, 40).is_empty(), "no entry runs as harness");
    assert_eq!(due(chain, 30), [kept], "the booked run stays");
}

#[test]
fn a_booked_run_its_program_refuses_is_reported_once_and_not_run_again() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "post somewhere", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(10, "nowhere", "lost"))],
    );
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");

    chain.at(11, 0);
    let ran = booking(chain, entry).unwrap().ran.expect("the run ran");
    assert!(ran.failed, "{}", ran.text);
    let [report] = reports(chain, thread).try_into().expect("one report");
    let told = report.contains(" refused\n") && report.ends_with(&ran.text);
    assert!(told, "{report}");
    assert!(due(chain, 10).is_empty());
    chain.at(30, 0);
    assert_eq!(reports(chain, thread).len(), 1, "it is not tried again");
    assert_eq!(author(chain, "lost"), None);
}

#[test]
fn a_booked_run_the_kernel_undoes_ends_its_booking_and_wakes_the_conversation() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "post at block 10", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(10, "general", "lost"))],
    );
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");
    let refusal = abi::Refusal::new(abi::reason::EXHAUSTED, "no fuel left");
    let forged = Op::Unran {
        run: crate::OwnRun::Booked,
        refused: scheduler::RunRefused {
            entry,
            refusal: refusal.clone(),
        },
    };
    let error = chain.submit(signed(ADA), PROGRAM, &forged).unwrap_err();
    assert_eq!(error.code, code::UNAUTHORIZED, "{error:?}");

    let ran = abi::kernel::scheduler::Ask::Ran {
        entry,
        receipt: abi::Receipt {
            program: PROGRAM.into(),
            outcome: abi::Outcome::Rejected(refusal),
            events: Vec::new(),
            nested: Vec::new(),
        },
    };
    chain
        .kernel(scheduler::PROGRAM, abi::kernel::Ask::Scheduler(ran))
        .unwrap();
    chain.at(7, 0);
    let ran = booking(chain, entry).unwrap().ran.expect("the run ended");
    assert!(ran.failed && ran.text.contains("no fuel left"), "{ran:?}");
    let [report] = reports(chain, thread).try_into().expect("one report");
    assert!(report.contains("no fuel left"), "{report}");
    assert_eq!(called(chain).len(), 1, "the report asks the model");
}

#[test]
fn only_the_scheduler_runs_a_booked_run_and_only_its_booker_cancels_it() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book a run", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(30, "general", "mine"))],
    );
    let entry = entry_of(chain, thread, "b1");
    for origin in [signed(ADA), Origin::Program(PROGRAM.into())] {
        let error = chain.submit(origin, PROGRAM, &Op::RunBooked).unwrap_err();
        assert_eq!(error.code, code::UNAUTHORIZED, "{error:?}");
    }
    let unbook = Op::Unbook { entry };
    let error = chain.submit(signed(ADA), PROGRAM, &unbook).unwrap_err();
    assert_eq!(error.code, code::UNAUTHORIZED, "{error:?}");
    let book = |thread| Op::Book {
        height: 40,
        target: chat::PROGRAM.into(),
        payload: Vec::new(),
        thread,
    };
    let error = chain
        .submit(signed(ADA), PROGRAM, &book(Some(thread)))
        .unwrap_err();
    assert_eq!(error.code, code::INVALID_INPUT, "{error:?}");
    let unrun = chain.submit(signed(ADA), PROGRAM, &book(None));
    assert!(unrun.is_err(), "harness runs no user's account");
    assert!(booking(chain, entry).is_some());
    assert!(due(chain, 40).is_empty());
}

fn refused_to_an_agent(tool: &str, input: impl FnOnce(&World, u64) -> Value) -> (World, u64) {
    refused_to_an_agent_in(schemed(), tool, input)
}

fn refused_to_an_agent_in(
    world: World,
    tool: &str,
    input: impl FnOnce(&World, u64) -> Value,
) -> (World, u64) {
    let thread = world.opened("m1", "act as harness", Some(WINDOW));
    let input = input(&world, thread);
    turn(&world, 3, &[("f1", tool, input)]);
    let text = refused(&world.chain, thread, "f1");
    assert!(text.starts_with(code::UNAUTHORIZED), "{text}");
    (world, thread)
}

fn call(program: &str, op: Value) -> Value {
    json!({ "program": program, "op": op })
}

#[test]
fn a_forged_attribution_reaches_no_conversation() {
    let forged = |world: &World, _| {
        let change = json!({ "attributed": {
            "seq": 1,
            "source": { "program": chat::PROGRAM, "object": { "kind": "message", "id": "forged" } },
            "revision": 1,
            "recipient": world.agent,
            "reason": "mention",
            "kind": "added",
            "detail": "",
            "actor": { "account": world.ada },
            "cause": "direct",
            "height": 1,
        } });
        call(PROGRAM, change)
    };
    let (world, thread) = refused_to_an_agent("network_call", forged);
    let posts = frames(&world.chain, thread)
        .into_iter()
        .filter(|body| body.heard_input())
        .count();
    assert_eq!(posts, 1, "only the real mention reached the agent");
}

#[test]
fn a_forged_model_event_reaches_no_thread() {
    refused_to_an_agent("network_call", |_, thread| {
        let event = json!({ "streamed": {
            "thread": thread,
            "event": { "id": 0, "seq": 0, "data": "" },
        } });
        call(PROGRAM, event)
    });
}

#[test]
fn an_egress_request_streamed_to_harness_is_never_made() {
    let (world, _) = refused_to_an_agent("network_call", |_, thread| {
        let stream = json!({ "request": {
            "request": { "relay": { "note": abi::hex(b"forged") } },
            "delivery": { "events": { "deliver": abi::hex(&streamed_as(thread)) } },
            "wait": null,
        } });
        call(egress::PROGRAM, stream)
    });
    let forged = Request::Relay {
        note: b"forged".to_vec(),
    };
    let made = assigned(&world.chain, RELAY)
        .iter()
        .any(|row| row.request == forged);
    assert!(!made, "egress holds no such request");
}

#[test]
fn an_agent_runs_no_booked_run_itself() {
    refused_to_an_agent("network_call", |_, _| call(PROGRAM, json!("run_booked")));
}

#[test]
fn an_agent_relays_no_booked_run_to_harness_under_any_id_harness_is_seated_at() {
    let world = schemed_as(ELSEWHERE);
    refused_to_an_agent_in(world, "network_call", |_, _| {
        call(ELSEWHERE, json!("run_booked"))
    });
}

#[test]
fn an_agent_sends_attribution_nothing_as_harness() {
    refused_to_an_agent("network_call", |_, _| {
        call(
            attribution::PROGRAM,
            json!({ "register": { "deliver": "" } }),
        )
    });
    refused_to_an_agent("network_call", |_, _| {
        call(
            attribution::PROGRAM,
            json!({ "report_batch": { "reports": [] } }),
        )
    });
}

#[test]
fn a_run_booked_for_the_scheduler_is_refused_by_the_scheduler_when_it_runs() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book a cancel", Some(WINDOW));
    let cancel = json!({ "cancel": { "entry": 0 } });
    let booked = json!({ "height": 50, "program": "scheduler", "op": cancel });
    turn(&world, 3, &[("b1", "schedule_run", booked)]);
    let entry = entry_of(chain, thread, "b1");
    chain.at(51, 0);
    let ran = booking(chain, entry).unwrap().ran.expect("the run ran");
    let refused_by_the_scheduler = ran.failed && ran.text.starts_with(code::UNAUTHORIZED);
    assert!(refused_by_the_scheduler, "{}", ran.text);
}

fn entries(listed: &Value) -> Vec<u64> {
    let rows = listed["runs"].as_array().unwrap();
    rows.iter()
        .map(|row| row["entry"].as_u64().unwrap())
        .collect()
}

#[test]
fn the_list_is_newest_first_a_page_at_a_time_and_leaves_out_what_ran_when_asked() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book four runs", Some(WINDOW));
    let runs = [
        ("b1", "schedule_run", book(20, "general", "one")),
        ("b2", "schedule_run", book(20, "general", "two")),
        ("b3", "schedule_run", book(20, "general", "three")),
        ("b4", "schedule_run", book(6, "general", "four")),
    ];
    turn(&world, 3, &runs);
    let calls = ["b1", "b2", "b3", "b4"];
    let mut booked: Vec<u64> = calls
        .iter()
        .map(|call| entry_of(chain, thread, call))
        .collect();
    let ran = booked[3];
    booked.sort_unstable_by(|a, b| b.cmp(a));
    said(chain, 5, "Booked.");
    chain.at(7, 0);
    assert!(
        booking(chain, ran).unwrap().ran.is_some(),
        "the run at 6 ran"
    );

    turn(&world, 9, &[("l1", "schedule_list", json!({ "limit": 3 }))]);
    let first = answered(chain, thread, "l1");
    assert_eq!(entries(&first), booked[..3]);
    let next = first["next"].clone();
    assert!(next.is_string(), "{first}");
    said(chain, 11, "Listed.");
    world.mention("m2", "and the older ones?");

    let rest = json!({ "limit": 3, "cursor": next });
    turn(&world, 13, &[("l2", "schedule_list", rest)]);
    let second = answered(chain, thread, "l2");
    assert_eq!(entries(&second), booked[3..]);
    assert_eq!(second["next"], Value::Null);
    said(chain, 15, "Listed.");
    world.mention("m3", "only the waiting ones");

    let waiting = json!({ "pending_only": true });
    turn(&world, 17, &[("l3", "schedule_list", waiting)]);
    let pending: Vec<u64> = booked
        .iter()
        .copied()
        .filter(|entry| *entry != ran)
        .collect();
    let third = answered(chain, thread, "l3");
    assert_eq!(entries(&third), pending);
    assert_eq!(third["next"], Value::Null);
}

pub(super) fn asked_after_a_long_wait(chain: &MockChain) {
    chain.at(3, 1_000_000);
    super::resume::limited_until(chain, "1100");
    chain.at(4, 1_010_000);
    assert!(called(chain).is_empty(), "the model waits out its limit");
    chain.at(13, 1_100_000);
    chain.at(14, 1_100_000);
    assert_eq!(called(chain).len(), 1, "asked again at the reset");
}

fn within(blocks: u64, mut run: Value) -> Value {
    let fields = run.as_object_mut().unwrap();
    fields.remove("height");
    fields.insert("blocks".into(), json!(blocks));
    run
}

#[test]
fn a_run_booked_in_blocks_counts_them_from_the_block_its_call_runs_in_after_a_long_wait() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake yourself in 5 blocks", Some(WINDOW));
    asked_after_a_long_wait(chain);
    let calls = [
        ("s1", "schedule_run", book(8, "general", "stale")),
        ("b1", "schedule_run", within(5, book(8, "general", "fresh"))),
    ];
    turn_timed(&world, 15, 1_110_000, &calls);
    refused(chain, thread, "s1");
    let entry = entry_of(chain, thread, "b1");
    assert_eq!(
        answered(chain, thread, "b1")["in"],
        "about 5 seconds, at a block a second"
    );
    let waiting = booking(chain, entry).expect("the run is booked");
    assert!(
        waiting.booked > 8,
        "the call ran after the model's wait: {}",
        waiting.booked
    );
    assert_eq!(
        waiting.height,
        waiting.booked + 5,
        "five blocks from the block the call ran in"
    );
    chain.at(waiting.height - 1, 1_200_000);
    assert_eq!(
        author(chain, "fresh"),
        None,
        "nothing runs before its block"
    );
    chain.at(waiting.height + 1, 1_210_000);
    let agent = Principal::Account(world.agent);
    assert_eq!(author(chain, "fresh"), Some(agent));
    assert_eq!(author(chain, "stale"), None);
}

#[test]
fn a_run_booked_at_a_height_and_in_blocks_at_once_is_refused_and_books_nothing() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book it twice over", Some(WINDOW));
    let mut both = book(20, "general", "both");
    both["blocks"] = json!(5);
    turn(&world, 3, &[("b1", "schedule_run", both)]);
    let text = refused(chain, thread, "b1");
    assert!(text.starts_with(code::INVALID_INPUT), "{text}");
    assert!(due(chain, 20).is_empty(), "nothing is booked at its height");
    assert!(due(chain, 9).is_empty(), "nor in its blocks");
}

#[test]
fn a_booked_run_reports_to_the_conversation_new_thread_started_in_place_of_the_one_that_booked_it()
{
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake yourself at block 10", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(10, "general", "wake"))],
    );
    let entry = entry_of(chain, thread, "b1");
    said(chain, 5, "Booked.");
    let heir = super::places::renewed(&world);
    assert!(thread_row(chain, thread).closed);
    let pending = Wake::Booking { entry };
    assert!(super::wakes::wakes_of(chain, heir).contains(&pending));
    assert!(!super::wakes::wakes_of(chain, thread).contains(&pending));
    chain.at(11, 0);
    assert!(!super::wakes::wakes_of(chain, heir).contains(&pending));
    assert!(booking(chain, entry).unwrap().ran.is_some(), "the run ran");
    let ran_as_you = |thread: u64| {
        reports(chain, thread)
            .iter()
            .filter(|text| text.starts_with("harness run entry="))
            .count()
    };
    assert_eq!(ran_as_you(heir), 1, "{:?}", reports(chain, heir));
    assert_eq!(ran_as_you(thread), 0);
    let undelivered = frames(chain, thread)
        .into_iter()
        .any(|body| body.text().contains("Not delivered"));
    assert!(!undelivered, "{:?}", frames(chain, thread));
}

#[test]
fn a_booked_run_reports_past_a_closed_heir_to_the_conversation_open_now() {
    let world = schemed();
    let chain = &world.chain;
    let first = world.opened("m1", "wake yourself at block 10", Some(WINDOW));
    turn(
        &world,
        3,
        &[("b1", "schedule_run", book(10, "general", "wake"))],
    );
    let entry = entry_of(chain, first, "b1");
    said(chain, 5, "Booked.");
    let second = super::places::renewed(&world);
    world.mention("m2", "still on it?");
    said(chain, 7, "Yes.");
    let third = super::places::renewed(&world);
    assert!(
        thread_row(chain, second).closed,
        "the second closes once its turn ends"
    );
    let pending = Wake::Booking { entry };
    assert!(super::wakes::wakes_of(chain, third).contains(&pending));
    assert!(!super::wakes::wakes_of(chain, second).contains(&pending));
    assert!(!super::wakes::wakes_of(chain, first).contains(&pending));
    chain.at(11, 0);
    assert!(!super::wakes::wakes_of(chain, third).contains(&pending));
    assert!(booking(chain, entry).unwrap().ran.is_some(), "the run ran");
    let ran_as_you = |thread: u64| {
        frames(chain, thread)
            .into_iter()
            .chain(held(chain, thread))
            .filter(|body| body.text().starts_with("harness run entry="))
            .count()
    };
    assert_eq!(ran_as_you(third), 1, "{:?}", reports(chain, third));
    assert_eq!(ran_as_you(second), 0, "{:?}", frames(chain, second));
    assert_eq!(ran_as_you(first), 0);
}

fn note_at(time: &str) -> Value {
    let op = json!({ "note_to_self": { "text": "Which tasks are still open?" } });
    json!({ "time": time, "program": PROGRAM, "op": op })
}

fn booked_for(chain: &MockChain, entry: u64) -> Option<u64> {
    let asked = Query::BookedFor { entry };
    let Reply::BookedFor(time) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers when a run is booked for")
    };
    time
}

/// One booking a turn: of calls made together, a result that lands while the model is asked wakes the
/// conversation again, and it would not rest yet.
#[test]
fn the_words_and_the_instant_name_the_same_earliest_booking() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "come back", Some(WINDOW));
    let later = note_at("2027-01-01T08:15:00+09:00");
    turn(&world, 3, &[("later", "schedule_run", later)]);
    let height = book(30, "general", "wake");
    turn(&world, 5, &[("height", "schedule_run", height)]);
    let first = note_at("2027-01-01T02:50:07+09:00");
    turn(&world, 7, &[("first", "schedule_run", first)]);
    said(chain, 9, "I'll come back.");
    for call in ["later", "height", "first"] {
        succeeded(chain, thread, call);
    }
    let which = agents_trait::Which::These(vec![thread]);
    let work = super::by_trait::works(chain, which).pop().expect("open");
    assert!(!work.is_at_work);
    let at = store::standings::On::Words("2026-12-31 17:50:07 UTC".into());
    assert_eq!(work.waits_on, Some(at));
    assert_eq!(work.booked_for.0, Some(1_798_739_407_000));
}

#[test]
fn an_idle_conversation_gives_its_scheduled_time_not_the_block_that_booked_it() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "come back", Some(WINDOW));
    let next = note_at("2027-01-01T08:15:00+09:00");
    turn(&world, 3, &[("b1", "schedule_run", next)]);
    let work = || {
        let which = agents_trait::Which::These(vec![thread]);
        super::by_trait::works(chain, which).pop().expect("open")
    };
    assert!(work().is_at_work);
    assert_eq!(work().waits_on, None);
    assert_eq!(work().booked_for.0, None);
    said(chain, 5, "I'll come back.");
    assert!(!work().is_at_work);
    let at = store::standings::On::Words("2026-12-31 23:15 UTC".into());
    assert_eq!(work().waits_on, Some(at));
    assert_eq!(work().booked_for.0, Some(1_798_758_900_000));
    chain.at(7, 1_798_758_900_000);
    chain.at(9, 1_798_758_900_000);
    assert!(work().is_at_work);
    chain.at(11, 1_798_758_900_000);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Done." }]),
        "end_turn",
    );
    assert!(!work().is_at_work);
    assert_eq!(work().waits_on, None);
    assert_eq!(work().booked_for.0, None);
}

#[test]
fn a_note_booked_for_a_time_wakes_its_conversation_in_the_first_block_at_it() {
    const NINE: u64 = 86_400_000;
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "nine in the morning, Seoul time", Some(WINDOW));
    let nine = note_at("1970-01-02T09:00:00+09:00");
    turn(&world, 3, &[("b1", "schedule_run", nine)]);
    let entry = entry_of(chain, thread, "b1");
    let booked = answered(chain, thread, "b1");
    assert_eq!(
        ["time", "now", "in", "day"].map(|key| booked[key].as_str().unwrap()),
        [
            "1970-01-02T09:00:00+09:00",
            "1970-01-01T09:00:00+09:00",
            "1d 0h 0m",
            "tomorrow"
        ],
        "its date and hour stand in the zone it was named in, beside how far off it is"
    );
    turn(&world, 5, &[("l1", "schedule_list", json!({}))]);
    let listed = answered(chain, thread, "l1");
    let row = &listed["runs"][0];
    assert_eq!(
        (&row["time"], &row["height"]),
        (&json!("1970-01-02T00:00:00Z"), &Value::Null)
    );
    assert_eq!(booked_for(chain, entry), Some(NINE));
    said(chain, 7, "Booked.");

    chain.at(90, NINE - 1);
    assert_eq!(booking(chain, entry).unwrap().ran, None, "it is not nine");
    chain.at(92, NINE);
    chain.at(94, NINE);
    let booked = booking(chain, entry).unwrap();
    let ran = booked.ran.expect("the run ran");
    assert_eq!(
        (booked.height, ran.height),
        (92, 92),
        "its row names the block it ran in"
    );
    assert_eq!(booked_for(chain, entry), None);
    let [report] = reports(chain, thread).try_into().expect("one report");
    assert!(report.contains("Which tasks are still open?"), "{report}");
    assert_eq!(called(chain).len(), 1, "the note asks the model");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    assert!(
        sent.contains(" answered time=1970-01-02T00:00:00Z\\n"),
        "it says the day it wakes on: {sent}"
    );
}

/// What of these agents' stands on the days, as `origin` is answered that says it asks for `reader`.
fn on_days(
    chain: &MockChain,
    (origin, reader): (Origin, Option<AccountNumber>),
    (from, to): (&str, &str),
    of: AccountNumber,
) -> Vec<dated_trait::Dated> {
    let asked = dated_trait::Query::Between {
        list: vec!["agents".to_owned()],
        days: dated_trait::Days {
            from: from.to_owned(),
            to: to.to_owned(),
        },
        of: vec![of],
        reader,
        page: PageRequest::every(),
    };
    let asked = ::program::within::Sealed::of::<dated_trait::Op>(&asked);
    let answer = chain.query_as(origin, PROGRAM, &asked).unwrap();
    let dated_trait::Reply::Between(there) = answer else {
        panic!("harness answers what is booked between two days")
    };
    let there = there.items.iter();
    there.filter_map(abi::open::Open::read).collect()
}

fn a_calendar() -> Origin {
    Origin::Program("calendar".into())
}

#[test]
fn what_an_agent_booked_stands_on_its_day_until_it_runs() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "nine in the morning, Seoul time", Some(WINDOW));
    let nine = note_at("1970-01-02T09:00:00+09:00");
    let mut post = book(40, "general", "wake");
    post["time"] = json!("1970-01-02T09:30:00+09:00");
    post.as_object_mut().unwrap().remove("height");
    let of_a_block = book(90, "general", "at a block");
    turn(
        &world,
        3,
        &[
            ("b1", "schedule_run", nine),
            ("b2", "schedule_run", post),
            ("b3", "schedule_run", of_a_block),
        ],
    );
    let on = |from: &str, to: &str, of: AccountNumber| {
        let for_ada = (a_calendar(), Some(world.ada));
        on_days(chain, for_ada, (from, to), of)
    };
    let there = on("1970-01-01", "1970-01-02", world.agent);
    let told: Vec<(&str, &str)> = there
        .iter()
        .map(|one| (one.title.as_str(), one.starts.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            ("Which tasks are still open?", "1970-01-02 00:00"),
            ("wake up", "1970-01-02 00:30"),
        ],
        "one booked for a block has no date"
    );
    let path = [world.agent.to_string(), format!("~{thread}")];
    assert_eq!(there[0].path, path);
    assert_eq!(there[0].whose, [world.agent]);
    assert!(on("1970-01-03", "1970-01-09", world.agent).is_empty());
    assert!(on("1970-01-01", "1970-01-02", world.ada).is_empty());
}

#[test]
fn what_an_agent_booked_in_private_stands_on_its_day_for_those_who_read_there() {
    let world = schemed();
    let chain = &world.chain;
    let room = super::sight::alone(&world);
    world.post(ADA, &room, "ask", "Nine in the morning, Seoul time");
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let nine = note_at("1970-01-02T09:00:00+09:00");
    turn(&world, 3, &[("b1", "schedule_run", nine)]);
    let there = |origin: Origin, reader: Option<AccountNumber>| {
        let days = ("1970-01-01", "1970-01-02");
        on_days(chain, (origin, reader), days, world.agent).len()
    };
    assert_eq!(there(a_calendar(), Some(world.ada)), 1);
    assert_eq!(there(a_calendar(), None), 0);
    assert_eq!(there(signed(ADA), None), 1, "she asks for herself");
    let of_ada = there(signed(BO), Some(world.ada));
    assert_eq!(of_ada, 0, "he asks for nobody but himself");
}

#[test]
fn a_run_booked_for_no_time_to_come_is_refused_saying_what_time_it_is() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book three runs", Some(WINDOW));
    let mut twice = note_at("1970-01-02T09:00:00+09:00");
    twice["blocks"] = json!(5);
    let runs = [
        ("b1", "schedule_run", note_at("1969-12-31T23:59:00Z")),
        ("b2", "schedule_run", note_at("tomorrow at nine")),
        ("b3", "schedule_run", twice),
    ];
    turn(&world, 3, &runs);
    let over = refused(chain, thread, "b1");
    assert!(
        over.contains("is over: it is 1970-01-01T00:00:00Z now, and that hour comes next at 1970-01-01T23:59:00Z"),
        "{over}"
    );
    let unread = refused(chain, thread, "b2");
    assert!(unread.contains("is no time: write its date"), "{unread}");
    let two = refused(chain, thread, "b3");
    assert!(two.contains("booked for one moment"), "{two}");
}
