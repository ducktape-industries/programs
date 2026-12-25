//! An agent that keeps a number of conversations at work is told once, in its current conversation,
//! as one comes to rest and fewer are, and again only after a conversation of the agent opens or
//! closes or the one told hears someone's word.
use super::accounts::{limited_as, says_as, turns_open};
use super::places::{channel, opened_at};
use super::*;
use crate::{KeptAtWork, ToldOfRoom};

fn keeps(world: &World, number: u64) {
    let front = format!("+++\nkeep_at_work = {number}\n");
    let file = md(&scout()).replacen("+++\n", &front, 1);
    commit(&world.chain, ADA, CONFIG, &file);
}

fn hears(world: &World, room: &str, id: &str) {
    let word = format!("<@{}> look at this", world.agent);
    world.post(ADA, room, id, &word);
    world.answered();
}

pub(super) fn told(chain: &MockChain, thread: u64) -> Vec<(u64, u64)> {
    let bodies = frames(chain, thread).into_iter();
    let bodies = bodies.chain(held(chain, thread));
    bodies
        .filter_map(|body| match body {
            Body::Harness {
                notice: HarnessNotice::RoomForWork { at_work, keep },
            } => Some((at_work, keep)),
            _ => None,
        })
        .collect()
}

fn kept(chain: &MockChain, agent: AccountNumber) -> Option<KeptAtWork> {
    let asked = Query::KeptAtWork { agent };
    let Reply::KeptAtWork(kept) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("KeptAtWork answers KeptAtWork")
    };
    kept.map(|kept| kept.read().expect("this build reads what it wrote"))
}

fn told_with_nothing_to_start(world: &World) -> u64 {
    let chain = &world.chain;
    let current = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    says_as(chain, current, "a");
    assert_eq!(told(chain, current), [(0, 2)]);
    chain.at(4, 0);
    says_as(chain, current, "a");
    assert!(called(chain).is_empty(), "it rests once it answered that");
    current
}

#[test]
fn an_agent_with_fewer_at_work_than_it_keeps_is_told_once_however_often_others_rest() {
    let world = world();
    let chain = &world.chain;
    keeps(&world, 2);
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let current = told_with_nothing_to_start(&world);
    for (block, id) in [(5, "o1"), (6, "o2"), (7, "o3")] {
        hears(&world, "ops", id);
        chain.at(block, 0);
        says_as(chain, ops, "a");
        assert!(called(chain).is_empty(), "no one is asked after {id}");
    }
    assert_eq!(told(chain, current).len(), 1);
    let not_harness = chain.submit(signed(ADA), PROGRAM, &Op::Rested { thread: ops });
    assert_eq!(not_harness.unwrap_err().code, ::program::code::UNAUTHORIZED);
}

#[test]
fn a_conversation_that_opens_or_closes_lets_it_be_told_again() {
    let world = world();
    let chain = &world.chain;
    keeps(&world, 2);
    channel(&world, "ops");
    channel(&world, "docs");
    let ops = opened_at(&world, "ops");
    let current = told_with_nothing_to_start(&world);
    let docs = opened_at(&world, "docs");
    hears(&world, "docs", "d1");
    chain.at(5, 0);
    says_as(chain, docs, "a");
    assert_eq!(told(chain, current).len(), 2, "docs opened since");
    chain.at(6, 0);
    says_as(chain, current, "a");
    let close = Op::Close { thread: docs };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    hears(&world, "ops", "o1");
    chain.at(7, 0);
    says_as(chain, ops, "a");
    assert_eq!(told(chain, current).len(), 3, "docs closed since");
}

#[test]
fn someones_word_to_the_one_told_lets_it_be_told_again() {
    let world = world();
    let chain = &world.chain;
    keeps(&world, 2);
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let current = told_with_nothing_to_start(&world);
    hears(&world, "general", "m2");
    chain.at(5, 0);
    says_as(chain, current, "a");
    assert_eq!(told(chain, current).len(), 2, "a person spoke to it");
    chain.at(6, 0);
    says_as(chain, current, "a");
    let hand = Op::Hand {
        from: ops,
        to: current,
        text: "Two tasks are put aside for later.".into(),
    };
    let its_own = signed(&key_of(world.agent));
    chain.submit(its_own, PROGRAM, &hand).unwrap();
    chain.at(7, 0);
    says_as(chain, current, "a");
    assert_eq!(told(chain, current).len(), 3, "another of its own spoke");
}

#[test]
fn its_own_notices_are_no_ones_word() {
    let call_ended = HarnessNotice::Call {
        tool: "bash".into(),
        call: "toolu_1".into(),
        about: "a command".into(),
        said: crate::CallSaid::Ended { said: "0".into() },
    };
    let room = HarnessNotice::RoomForWork {
        at_work: 0,
        keep: 2,
    };
    for notice in [call_ended, room] {
        let body = Body::Harness { notice };
        assert!(!body.someones_word(), "{body:?}");
    }
}

#[test]
fn as_many_at_work_as_it_keeps_tells_nothing_until_one_rests() {
    let world = world();
    let chain = &world.chain;
    keeps(&world, 1);
    let current = world.opened("m1", "hello", Some(WINDOW));
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    hears(&world, "ops", "o1");
    chain.at(3, 0);
    says_as(chain, current, "a");
    assert!(told(chain, current).is_empty(), "ops is at work");
    chain.at(4, 0);
    says_as(chain, ops, "a");
    assert_eq!(told(chain, current), [(0, 1)]);
}

#[test]
fn a_current_conversation_in_a_turn_is_told_as_it_rests() {
    let world = world();
    let chain = &world.chain;
    keeps(&world, 3);
    let current = world.opened("m1", "hello", Some(WINDOW));
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    hears(&world, "ops", "o1");
    chain.at(3, 0);
    says_as(chain, ops, "a");
    assert!(told(chain, current).is_empty(), "it is in a turn");
    chain.at(4, 0);
    says_as(chain, current, "a");
    assert_eq!(told(chain, current), [(0, 3)]);
}

#[test]
fn a_conversation_waiting_out_a_providers_limit_still_has_work_in_hand() {
    let world = world();
    let chain = &world.chain;
    keeps(&world, 1);
    let current = world.opened("m1", "hello", Some(WINDOW));
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    hears(&world, "ops", "o1");
    chain.at(3, 0);
    limited_as(chain, ops, "a");
    chain.at(4, 0);
    assert!(turns_open(chain, ops).is_empty(), "it waits to ask again");
    assert_eq!(kept(chain, world.agent).unwrap().at_work, 2);
    says_as(chain, current, "a");
    assert!(told(chain, current).is_empty());
}

#[test]
fn an_agent_that_keeps_no_number_is_never_told() {
    let world = world();
    let chain = &world.chain;
    let current = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    says_as(chain, current, "a");
    keeps(&world, 0);
    hears(&world, "general", "m2");
    chain.at(4, 0);
    says_as(chain, current, "a");
    assert!(told(chain, current).is_empty());
    assert!(called(chain).is_empty());
}

#[test]
fn what_an_agent_keeps_and_whom_it_told_are_read_by_anyone() {
    let world = world();
    let chain = &world.chain;
    let none = KeptAtWork {
        keep: None,
        at_work: 0,
        told: None,
    };
    assert_eq!(kept(chain, world.agent), Some(none));
    keeps(&world, 2);
    let current = told_with_nothing_to_start(&world);
    let told = ToldOfRoom {
        conversation: current,
        height: 3,
    };
    let now = KeptAtWork {
        keep: Some(2),
        at_work: 0,
        told: Some(told),
    };
    assert_eq!(kept(chain, world.agent), Some(now));
    assert_eq!(kept(chain, world.bo), None, "a user is no agent");
}
