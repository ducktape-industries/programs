//! A message that gives the agent its turn is owed an answer where it was said: the heard input names
//! its line, a turn that ends without one is asked again once and then ends it unanswered, a post
//! naming it answers it only where the message was said, as does any post there or a mark; work
//! opened there or a closing conversation moves it (hand.rs a hand naming it), and take-over too.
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
    let post = json!({ "at": room_at(channel), "text": "on it", "owed": owed });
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
fn a_refused_end_still_lets_its_record_go() {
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
    assert!(owed_lines(chain, world.agent).is_empty());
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

#[test]
fn a_mark_answers_it_without_a_post() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    assert!(!owed_lines(chain, world.agent).is_empty());
    world.answered();
    assert!(owed_lines(chain, world.agent).is_empty());
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(asked_again(chain, first).is_empty());
}

#[test]
fn a_post_at_its_place_answers_it_unnamed_and_one_elsewhere_does_not() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    let elsewhere = json!({ "at": room_at("j-a"), "text": "noting it" });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", elsewhere)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    assert_eq!(owed_lines(chain, world.agent), lines);
    chain.at(5, 0);
    let here = json!({ "at": room_at("general"), "text": "on it" });
    model_says(
        chain,
        json!([tool_use("toolu_b", "post", here)]),
        "tool_use",
    );
    chain.at(6, 0);
    let_call_run(chain, "toolu_b");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn taking_over_carries_each_answer_still_owed_and_lets_the_older_rows_go() {
    use crate::take_over::{HANDED_ON, Held, OWED_HELD, STALL_TOLD, Stage, TAKEN_OVER};
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let [mine] = owed_lines(chain, world.agent)[..] else {
        panic!("one record")
    };
    let id = harness();
    let record = {
        let ctx = chain.host(&id).exec(chain.env(&id));
        crate::owed::RECORDS.get(&ctx, &mine).unwrap().unwrap()
    };
    world.answered();
    let by_id = ::conversations::Query::OwedFor {
        account: world.agent,
        message_id: "m1".into(),
    };
    let asked = ::conversations::Query::As {
        reader: ::program::Principal::Account(world.agent),
        query: abi::encode(&by_id),
    };
    let ::conversations::Reply::Owed(Some(line)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("conversations still owes its line")
    };
    {
        let ctx = chain.host(&id).exec(chain.env(&id));
        let held = Held {
            message_id: "m1".into(),
            channel: "general".into(),
            root: None,
            envelope: record.envelope.clone(),
            held_by: record.held_by,
            closed: None,
            asked: false,
        };
        OWED_HELD.put(&ctx, &(world.agent, line.id), &held);
        STALL_TOLD.put(&ctx, &first, &1);
        HANDED_ON.insert(&ctx, &first);
        ctx.delete(b"taken-over".to_vec());
    }
    let take = Op::TakeOverTurns { limit: 1 };
    chain.submit(signed(ADA), &id, &take).unwrap();
    for height in 3..64 {
        chain.at(height, 0);
    }
    let ctx = chain.host(&id).exec(chain.env(&id));
    assert_eq!(TAKEN_OVER.get(&ctx).unwrap(), Some((Stage::Done, None)));
    assert!(OWED_HELD.all(&ctx).unwrap().is_empty());
    assert!(STALL_TOLD.all(&ctx).unwrap().is_empty());
    assert!(!HANDED_ON.has(&ctx, &first));
    let carried = owed_lines(chain, world.agent);
    let [carried] = carried[..] else {
        panic!("{carried:?}")
    };
    assert_ne!(
        carried, mine,
        "the answer conversations still owed is a record again"
    );
}

fn held_by(chain: &MockChain, lines: &[u64]) -> Vec<Option<u64>> {
    let id = harness();
    let ctx = chain.host(&id).exec(chain.env(&id));
    let record = |line: &u64| crate::owed::RECORDS.get(&ctx, line).unwrap();
    lines
        .iter()
        .map(|line| record(line).and_then(|record| record.held_by))
        .collect()
}

#[test]
fn work_opened_at_its_place_takes_what_its_opener_owes_there() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let place = Place::Resource {
        resource: ::conversations::Resource::new(chat::PROGRAM, "room", "general"),
        root: Some(1),
    };
    let open = Op::OpenWork {
        thread: first,
        place,
        handoff: "fix the build there".into(),
    };
    let opened = chain
        .submit(signed(&key_of(world.agent)), harness(), &open)
        .unwrap();
    let work: u64 = abi::decode(&opened).unwrap();
    assert_eq!(held_by(chain, &lines), vec![Some(work); lines.len()]);
}

#[test]
fn work_opened_at_a_part_takes_what_its_opener_owes_at_that_part() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let [line] = owed_lines(chain, world.agent)[..] else {
        panic!("one record")
    };
    let page = ::conversations::Resource::new("ducktape-industries/pages", "page", "7");
    let block = vec![::conversations::Part::new("block", "5")];
    let at = ::conversations::Address::at(page, block);
    let id = harness();
    {
        let ctx = chain.host(&id).exec(chain.env(&id));
        let mut record = crate::owed::RECORDS.get(&ctx, &line).unwrap().unwrap();
        record.root_key = at.root_key();
        record.discussion = None;
        record.in_room = false;
        crate::owed::RECORDS.put(&ctx, &line, &record);
        let place = Place::Part { at, root: None };
        crate::owed::to_work(&ctx, first, 99, &place).unwrap();
    }
    assert_eq!(held_by(chain, &[line]), vec![Some(99)]);
}
