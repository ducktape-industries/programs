//! A message that gives the agent its turn is owed an answer where it was said: the heard input names
//! its line, a turn that ends without one is asked again once and then ends it unanswered, a post
//! naming it answers it only where the message was said, and a closing conversation hands it on.
use super::*;

fn ends(chain: &MockChain, text: &str) {
    model_says(chain, json!([{ "type": "text", "text": text }]), "end_turn");
}

fn told(chain: &MockChain, thread: u64) -> Vec<Body> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .collect()
}

fn heard_saying(chain: &MockChain, thread: u64, said: &str) -> Vec<String> {
    told(chain, thread)
        .into_iter()
        .filter(|body| matches!(body, Body::Heard { .. }))
        .map(|body| body.text())
        .filter(|text| text.ends_with(said))
        .collect()
}

fn asked_again(chain: &MockChain, thread: u64) -> Vec<Vec<u64>> {
    told(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Harness {
                notice: HarnessNotice::Unanswered { calls },
            } => Some(calls.iter().map(|call| call.owed).collect()),
            _ => None,
        })
        .collect()
}

fn answers(chain: &MockChain, channel: &str, call: &str, owed: &[u64]) {
    let post = json!({ "ends": true, "at": room_at(channel), "text": "on it", "owed": owed });
    model_says(chain, json!([tool_use(call, "post", post)]), "tool_use");
}

fn room(world: &World, id: &str) {
    let op = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn renewed(chain: &MockChain, op: &Op) -> u64 {
    let output = chain.submit(signed(ADA), PROGRAM, op).unwrap();
    abi::decode(&output).unwrap()
}

#[test]
fn the_heard_input_names_the_answer_it_owes() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let [line] = lines[..] else {
        panic!("{lines:?}")
    };
    let heard = heard_saying(chain, first, "fix the build");
    let [said] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(
        said.starts_with(&format!("heard owed={line} from=")),
        "{said}"
    );
}

#[test]
fn a_turn_ended_unanswered_is_asked_again_once_then_ends_it_unanswered() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(asked_again(chain, first), std::slice::from_ref(&lines));
    assert_eq!(owed_lines(chain, world.agent), lines);
    chain.at(4, 0);
    ends(chain, "Still noted.");
    assert_eq!(asked_again(chain, first), [lines]);
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_refused_end_is_told_and_leaves_its_line_open_with_conversations() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(asked_again(chain, first), std::slice::from_ref(&lines));
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    chain.at(4, 0);
    ends(chain, "Still noted.");
    assert_eq!(owed_lines(chain, world.agent), lines);
    let told = notices(chain, first);
    assert!(
        told.iter()
            .any(|text| text.contains("unanswered was refused")),
        "{told:?}"
    );
}

#[test]
fn a_post_naming_it_where_it_was_said_answers_it() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    answers(chain, "general", "toolu_p", &lines);
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let (posted, failed) = result_of(chain, first, "toolu_p");
    assert!(!failed, "{posted}");
    assert!(owed_lines(chain, world.agent).is_empty());
    chain.at(5, 0);
    assert!(called(chain).is_empty());
    assert!(asked_again(chain, first).is_empty());
}

#[test]
fn a_post_naming_it_elsewhere_is_refused_before_anything_is_sent() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    answers(chain, "j-a", "toolu_p", &lines);
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let (refused, failed) = result_of(chain, first, "toolu_p");
    assert!(failed, "{refused}");
    assert!(refused.contains("nothing was sent"), "{refused}");
    assert_eq!(owed_lines(chain, world.agent), lines);
}

#[test]
fn a_conversation_closed_before_answering_hands_it_to_the_live_one() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "remember the deploy", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let [line] = lines[..] else {
        panic!("{lines:?}")
    };
    let second = renewed(chain, &Op::NewThread { agent: world.agent });
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(thread_row(chain, first).closed);
    let carried = heard_saying(chain, second, "remember the deploy");
    let [carried] = &carried[..] else {
        panic!("{carried:?}")
    };
    let from = format!("heard owed={line} closed={first} ");
    assert!(carried.starts_with(&from), "{carried}");
    assert!(asked_again(chain, first).is_empty());
}

#[test]
fn a_line_answered_elsewhere_is_let_go_at_the_turns_end() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened("m1", "fix the build", Some(WINDOW));
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(asked_again(chain, first).is_empty());
    assert!(called(chain).is_empty());
}
