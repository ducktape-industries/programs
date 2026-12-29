//! A frame that waited for a file goes on only with what is still its own, and what an update cuts
//! off while it waits is the new code's to go on with.
use super::copies::{chunk, files_answer, files_are_asked};
use super::resting::room;
use super::room_for_work::told;
use super::stranded::{PODS, listed_world, resumed, run_file_moves_on, tooled, updated};
use super::*;
use crate::unheard::{UNHEARD, Unheard};

fn settings_move_on(chain: &MockChain) {
    let edited = Config {
        system: "Keep notes in /home/Ada.".into(),
        ..scout()
    };
    settings_are(chain, &md(&edited));
}

fn settings_are(chain: &MockChain, settings: &str) {
    commit(chain, ADA, CONFIG, settings);
    chain.stow_away(&chunk(settings.as_bytes()));
}

fn ran() -> Answer {
    Answer::Output(response(200, json!({ "exit_code": 0 })))
}

fn only_run(chain: &MockChain) -> RequestRow {
    let [run]: [RequestRow; 1] = assigned(chain, PODS).try_into().unwrap();
    run
}

fn heard(chain: &MockChain, thread: u64, text: &str) -> usize {
    let bodies = frames(chain, thread).into_iter().chain(held(chain, thread));
    let told = bodies.filter(|body| matches!(body, Body::Heard { .. }));
    told.filter(|body| body.text().contains(text)).count()
}

fn unheard(chain: &MockChain) -> usize {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    UNHEARD.all(&ctx).unwrap().len()
}

fn refused_deliveries(chain: &MockChain) -> Vec<String> {
    let asked = ::subscriptions::Query::Undelivered {
        subscriber: PROGRAM.into(),
        page: PageRequest::every(),
    };
    let said = chain.query(::subscriptions::PROGRAM, &asked).unwrap();
    let ::subscriptions::Reply::Undelivered(page) = said else {
        panic!("{said:?}");
    };
    page.items.into_iter().map(|row| row.refusal).collect()
}

fn rested(world: &World) -> u64 {
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    let done = json!([{ "type": "text", "text": "Hi." }]);
    model_says(&world.chain, done, "end_turn");
    thread
}

#[test]
fn a_call_another_wake_took_over_while_its_tools_file_was_read_runs_once() {
    let world = tooled();
    let chain = &world.chain;
    let thread = world.opened("m1", "deploy it", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "command": ["make", "deploy"] });
    model_says(chain, json!([tool_use("x1", "run", input)]), "tool_use");
    run_file_moves_on(chain, "Run one thing.");
    chain.at(5, 0);
    assert!(files_are_asked(chain), "its run waits for the file");
    run_file_moves_on(chain, "Run another thing.");
    resumed(chain, thread);
    chain.answer_reads().unwrap();
    chain.at(7, 0);
    let run = only_run(chain);
    assert!(files_are_asked(chain), "the run it was first booked for");

    files_answer(chain);
    assert_eq!(only_run(chain).id, run.id);
    answer(chain, &run, ran());
    let (text, failed) = result_of(chain, thread, "x1");
    assert!(!failed, "{text}");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_gather_cut_off_while_its_calls_tools_files_are_read_runs_again_and_ends() {
    let world = tooled();
    let chain = &world.chain;
    let thread = world.opened("m1", "deploy it", Some(WINDOW));
    chain.at(3, 0);
    let run = json!({ "tool": "run", "input": { "command": ["make", "deploy"] } });
    let gather = tool_use("g", "gather", json!({ "calls": [run] }));
    model_says(chain, json!([gather]), "tool_use");
    run_file_moves_on(chain, "Run one thing.");
    chain.at(5, 0);
    assert!(files_are_asked(chain), "the gather waits for the file");
    updated(chain, 6);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    files_answer(chain);
    chain.at(10, 0);
    answer(chain, &only_run(chain), ran());
    let (text, failed) = result_of(chain, thread, "g");
    assert!(!failed, "{text}");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_post_whose_hearing_an_update_cut_off_while_it_waited_is_heard_once() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    settings_move_on(chain);
    let asks = format!("<@{}> are you there?", world.agent);
    world.post_owing(ADA, "general", "m2", &asks);
    assert!(files_are_asked(chain));
    assert_eq!(unheard(chain), 1);
    updated(chain, 5);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    files_answer(chain);
    chain.at(8, 0);
    assert_eq!(heard(chain, thread, "are you there?"), 1);
    assert_eq!(unheard(chain), 0);
    assert_eq!(called(chain).len(), 1, "the model is asked");
    assert_eq!(refused_deliveries(chain), Vec::<String>::new());
}

#[test]
fn a_post_whose_turn_an_update_cut_off_is_heard_once_and_listed_as_refused_nowhere() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    let asks = format!("<@{}> are you there?", world.agent);
    world.post_owing(ADA, "general", "m2", &asks);
    assert_eq!(called(chain).len(), 1, "its turn waits on the model");
    updated(chain, 5);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    chain.at(8, 0);
    assert_eq!(heard(chain, thread, "are you there?"), 1);
    assert_eq!(refused_deliveries(chain), Vec::<String>::new());
}

#[test]
fn a_place_that_is_over_closes_every_conversation_there_before_any_of_them_is_waited_for() {
    let world = world();
    let chain = &world.chain;
    let opener = rested(&world);
    room(&world, "j-a");
    world.post_owing(ADA, "j-a", "m2", "The build goes here.");
    let resource = ::conversations::Resource::new(chat::PROGRAM, "room", "j-a");
    let works = [None, Some(1)].map(|root| -> u64 {
        let place = Place::Resource {
            resource: resource.clone(),
            root,
        };
        let open = Op::OpenWork {
            thread: opener,
            place,
            handoff: "Fix the build there.".into(),
        };
        let by = signed(&key_of(world.agent));
        abi::decode(&chain.submit(by, PROGRAM, &open).unwrap()).unwrap()
    });
    let its_own = ::program::Origin::Program(resource.program.as_str().into());
    let close = Op::CloseBound { resource };
    chain.submit(its_own, PROGRAM, &close).unwrap();
    assert_eq!(works.map(|work| thread_row(chain, work).closed), [true; 2]);
}

#[test]
fn a_post_deleted_while_its_hearing_waited_is_heard_by_no_one() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    let before = heard(chain, thread, "");
    settings_move_on(chain);
    let asks = format!("<@{}> are you there?", world.agent);
    world.post_owing(ADA, "general", "m2", &asks);
    assert!(files_are_asked(chain));
    let by_id = ::conversations::Query::MessageById {
        message_id: "m2".into(),
    };
    let said: ::conversations::Reply = chain.query(::conversations::PROGRAM, &by_id).unwrap();
    let ::conversations::Reply::Message(Some(post)) = said else {
        panic!("{said:?}");
    };
    let delete = ::conversations::Op::Delete {
        resource: chat::room("general"),
        seq: post.seq,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &delete)
        .unwrap();
    files_answer(chain);
    chain.at(6, 0);
    assert_eq!(heard(chain, thread, ""), before);
    assert_eq!(unheard(chain), 0);
    assert!(called(chain).is_empty(), "no turn starts");
}

#[test]
fn a_kept_hearing_that_is_refused_is_let_go_and_the_others_are_heard() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    settings_move_on(chain);
    let asks = format!("<@{}> are you there?", world.agent);
    world.post_owing(ADA, "general", "m2", &asks);
    let of_no_conversation = Unheard::Rest { thread: 999_999 };
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    UNHEARD.put(&ctx, &(chain.env(PROGRAM).height, 7), &of_no_conversation);
    assert_eq!(unheard(chain), 2);
    updated(chain, 5);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    files_answer(chain);
    chain.at(8, 0);
    assert_eq!(unheard(chain), 0);
    assert_eq!(heard(chain, thread, "are you there?"), 1);
}

#[test]
fn an_agent_is_told_it_has_room_once_the_settings_that_say_so_are_read() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    let keeps_two = md(&scout()).replacen("+++\n", "+++\nkeep_at_work = 2\n", 1);
    settings_are(chain, &keeps_two);
    let rest = Op::Rested { thread };
    let itself = ::program::Origin::Program(PROGRAM.into());
    chain.submit(itself, PROGRAM, &rest).unwrap();
    assert!(files_are_asked(chain));
    assert_eq!((unheard(chain), told(chain, thread)), (1, Vec::new()));
    files_answer(chain);
    assert_eq!(told(chain, thread), [(0, 2)]);
    assert_eq!(unheard(chain), 0);
}

#[test]
fn work_given_as_an_update_cut_off_its_hearing_still_reaches_its_agent() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    room(&world, "work");
    settings_move_on(chain);
    given_work(&world, "work", world.ada);
    assert_eq!(unheard(chain), 1);
    updated(chain, 5);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    files_answer(chain);
    chain.at(8, 0);
    assert_eq!(unheard(chain), 0);
    let given = world.threads().into_iter().find(|row| row.id != thread);
    let given = given.expect("the work has a conversation");
    assert_eq!(heard(chain, given.id, "given to you"), 1);
}

#[test]
fn a_hearing_that_waits_is_no_ones_to_take_over_while_its_own_code_runs() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = rested(&world);
    updated(chain, 4);
    settings_move_on(chain);
    let asks = format!("<@{}> are you there?", world.agent);
    world.post_owing(ADA, "general", "m2", &asks);
    chain.at(6, 0);
    resumed(chain, thread);
    chain.at(8, 0);
    assert_eq!(unheard(chain), 1);
    files_answer(chain);
    chain.at(10, 0);
    assert_eq!(heard(chain, thread, "are you there?"), 1);
}

#[test]
fn a_conversation_an_update_cut_off_while_it_waited_for_its_settings_goes_on() {
    let world = tooled();
    let chain = &world.chain;
    world.opened("m1", "deploy it", Some(WINDOW));
    room(&world, "aside");
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: "aside".into(),
        },
    };
    let aside = chain.submit(signed(ADA), PROGRAM, &open).unwrap();
    let aside: u64 = abi::decode(&aside).unwrap();
    chain.at(3, 0);
    let input = json!({ "command": ["make", "deploy"] });
    model_says(chain, json!([tool_use("x1", "run", input)]), "tool_use");
    chain.at(5, 0);
    settings_move_on(chain);
    answer(chain, &only_run(chain), ran());
    assert!(files_are_asked(chain) && called(chain).is_empty());
    updated(chain, 7);
    chain.cancel_parked(PROGRAM);
    resumed(chain, aside);
    files_answer(chain);
    chain.at(9, 0);
    files_answer(chain);
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(sent.contains("exit_code"), "{sent}");
}
