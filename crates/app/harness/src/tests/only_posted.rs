//! A turn a person's message gave that answered it and did nothing but post is asked once more, since
//! a model often says that it takes something on and stops. A turn that did anything else, left
//! something open or came from an agent is not, and the turn asked so ends whatever it did.
use super::*;

fn asked_what_is_left(chain: &MockChain, thread: u64) -> usize {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| {
            matches!(
                body,
                Body::Harness {
                    notice: HarnessNotice::OnlyPosted
                }
            )
        })
        .count()
}

fn asked_unanswered(chain: &MockChain, thread: u64) -> usize {
    frames(chain, thread)
        .iter()
        .filter(|body| {
            matches!(
                body,
                Body::Harness {
                    notice: HarnessNotice::Unanswered { .. }
                }
            )
        })
        .count()
}

fn says(text: &str) -> Value {
    json!({ "at": room_at("general"), "text": text })
}

fn topic() -> Value {
    json!({ "topic": "tidying the shared list" })
}

fn turn(world: &World, at: u64, calls: &[(&str, &str, Value)]) {
    super::schedule::turn(world, at, calls);
    world.chain.at(at + 2, 0);
}

#[test]
fn a_promise_is_asked_after_once_and_the_work_follows() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    turn(&world, 3, &[("p1", "post", says("On it."))]);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    let (request, _) = open_request(chain);
    let asked = provider_body(chain, &request).to_string();
    assert!(asked.contains("harness only-posted"), "{asked}");
    turn(&world, 6, &[("t1", "thread_topic", topic())]);
    turn(&world, 9, &[("p2", "post", says("The list is tidy."))]);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    assert!(called(chain).is_empty(), "the turn it was asked for ends");
}

#[test]
fn a_whole_answer_costs_one_more_ask_and_no_second_post() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "when is lunch?", Some(WINDOW));
    turn(&world, 3, &[("p1", "post", says("At noon."))]);
    assert_eq!(called(chain).len(), 1);
    nothing_left(chain, 6);
    chain.at(7, 0);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    assert!(called(chain).is_empty());
}

#[test]
fn a_turn_asked_what_is_left_that_only_posts_again_ends() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    turn(&world, 3, &[("p1", "post", says("On it."))]);
    turn(&world, 6, &[("p2", "post", says("Still on it."))]);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    assert!(called(chain).is_empty());
    world.post_owing(ADA, "general", "m2", &format!("<@{}> well?", world.agent));
    turn(&world, 9, &[("p3", "post", says("Any moment."))]);
    assert_eq!(
        asked_what_is_left(chain, thread),
        2,
        "another message gives another turn"
    );
}

#[test]
fn a_turn_that_did_anything_beside_its_post_is_not_asked() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    let calls = [
        ("t1", "thread_topic", topic()),
        ("p1", "post", says("The list is tidy.")),
    ];
    turn(&world, 3, &calls);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_post_after_the_work_of_the_same_turn_is_not_asked() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    turn(&world, 3, &[("t1", "thread_topic", topic())]);
    turn(&world, 6, &[("p1", "post", says("The list is tidy."))]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_run_booked_before_leaves_the_turn_unasked() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "post the menu at noon", Some(WINDOW));
    let noon = json!({
        "time": "1970-01-01T12:00:00Z",
        "program": PROGRAM,
        "op": { "note_to_self": { "text": "post the menu" } },
    });
    let calls = [
        ("b1", "schedule_run", noon),
        ("p1", "post", says("It goes up at noon.")),
    ];
    turn(&world, 3, &calls);
    super::schedule::succeeded(chain, thread, "b1");
    nothing_left(chain, 6);
    world.post_owing(ADA, "general", "m2", &format!("<@{}> thanks", world.agent));
    turn(&world, 7, &[("p2", "post", says("Until noon."))]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_turn_an_agents_message_gave_is_not_asked() {
    let world = world();
    let chain = &world.chain;
    agent_says(
        chain,
        "r1",
        &format!("<@{}> tidy the shared list", world.agent),
    );
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    turn(&world, 3, &[("p1", "post", says("On it."))]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_post_that_hands_the_turn_to_an_agent_is_not_asked() {
    let world = world();
    let chain = &world.chain;
    let ranger = super::accounts::agent_on(&world, "Ranger", MODEL, PROVIDER);
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    let handed = says(&format!("<@{ranger}> the shared list is yours to tidy"));
    turn(&world, 3, &[("p1", "post", handed)]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
}

#[test]
fn a_message_that_comes_before_the_ask_is_what_the_model_is_asked_with() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    chain.at(3, 0);
    world.post_owing(ADA, "general", "m2", &format!("<@{}> today", world.agent));
    turn(&world, 4, &[("p1", "post", says("On it."))]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    turn(&world, 7, &[("p2", "post", says("Today it is."))]);
    assert_eq!(asked_what_is_left(chain, thread), 1);
}

#[test]
fn a_turn_told_that_it_answered_nobody_is_not_asked_again_by_this() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "On it." }]);
    model_says(chain, words, "end_turn");
    assert_eq!(asked_unanswered(chain, thread), 1);
    turn(&world, 4, &[("p1", "post", says("On it."))]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_refused_post_said_again_right_is_asked_once() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    let nowhere = json!({ "at": room_at("nowhere"), "text": "On it." });
    turn(&world, 3, &[("p1", "post", nowhere)]);
    assert_eq!(asked_what_is_left(chain, thread), 0);
    turn(&world, 6, &[("p2", "post", says("On it."))]);
    assert_eq!(asked_what_is_left(chain, thread), 1);
}

#[test]
fn an_ask_its_provider_refuses_is_not_made_twice() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    turn(&world, 3, &[("p1", "post", says("On it."))]);
    let (request, _) = open_request(chain);
    let invalid =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad" } });
    answer(chain, &request, Answer::Output(response(400, invalid)));
    chain.at(7, 0);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    assert_eq!(super::final_errors::final_errors(&world).len(), 1);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    nothing_left(chain, 8);
    chain.at(9, 0);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    assert!(called(chain).is_empty());
}

#[test]
fn an_ask_its_node_lost_in_a_restart_is_asked_again_and_told_once() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "tidy the shared list", Some(WINDOW));
    turn(&world, 3, &[("p1", "post", says("On it."))]);
    let (request, _) = open_request(chain);
    let lost = "the halo restarted while this call was answered";
    lost_after_an_event(chain, &request, lost);
    chain.at(7, 0);
    let (again, _) = open_request(chain);
    assert_ne!(again.id, request.id);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    nothing_left(chain, 8);
    chain.at(9, 0);
    assert_eq!(asked_what_is_left(chain, thread), 1);
    assert!(called(chain).is_empty());
}
