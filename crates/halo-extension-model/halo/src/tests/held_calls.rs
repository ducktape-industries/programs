//! Calls held while no computer could take them: the one that may answer them sends them on, both as it
//! begins to run model and as whom it answers changes while it runs.
use abi::role::halo::{
    Capability, Event, FOLLOW, FollowAsk, LAND, PLACEMENT, QUERY, QueryAsk, SUBMIT, Seeding,
};
use halo_role::{Query, Reply};
use model::{ARRIVED, VERIFIED};
use program::MockHost;

use super::holding_nothing::{chain_beside, key};
use super::signing_in::{NODE, placed_with};
use super::*;

const HELD: [u64; 1] = [1];

struct Did {
    follows: Vec<FollowAsk>,
    sent: Vec<Op>,
}

fn at(event: &Event, held: &[u64]) -> Did {
    let chain = chain_beside(State::Ready);
    let rows = chain.0.clone();
    let ctx = rows.exec(MockHost::env(contract::PROGRAM));
    VERIFIED.insert(&ctx, &key());
    for call in held {
        ARRIVED.insert(&ctx, &(key().0, *call));
    }
    let host = MockHost::placed();
    chain.read_by(&host);
    let (mut follows, mut sent) = (Vec::new(), Vec::new());
    let (ran, _) = host.run_placed::<crate::ModelHalo>(event, |call| match call.target.as_str() {
        PLACEMENT => Ok(placed_with(vec![Capability::Loopback])),
        FOLLOW => {
            follows.push(abi::decode(&call.payload).unwrap());
            Ok(Vec::new())
        }
        QUERY => {
            let QueryAsk { program, query } = abi::decode(&call.payload).unwrap();
            Ok(told(&program, &query))
        }
        SUBMIT => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            assert_eq!(abi::decode::<Op>(&op).unwrap(), Op::OpenLanes);
            Ok(Vec::new())
        }
        LAND => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            sent.push(abi::decode(&op).unwrap());
            Ok(Vec::new())
        }
        other => Err(program::invalid(format!("{other} is no part of it"))),
    });
    ran.unwrap();
    Did { follows, sent }
}

fn told(program: &str, query: &[u8]) -> Vec<u8> {
    if let Ok(Query::Lane { .. }) = abi::decode(query) {
        return abi::encode(&Reply::Lane(None));
    }
    let nowhere = Reply::Slots {
        slots: Vec::new(),
        next: None,
    };
    let answer = match program {
        abi::role::PROGRAMS => followed_trait::mock::roster(program, query, &MockHost::roles()),
        _ => followed_trait::mock::answered(program, query, |_| Ok(abi::encode(&nowhere))),
    };
    answer.expect("it asks what it can follow")
}

fn slot_follow(did: &Did) -> u32 {
    let its_slot = abi::encode(&halo_role::slot_asked(contract::PROGRAM, &NODE, None));
    let ask = did
        .follows
        .iter()
        .find(|ask| ask.prefixes.contains(&its_slot));
    ask.expect("it follows whom it answers").id
}

fn sends_on() -> [Op; 1] {
    [Op::Unroutable { provider: key().0 }]
}

#[test]
fn a_computer_that_begins_to_run_model_sends_on_what_was_held_while_it_was_away() {
    let began = at(&Event::Placed { id: 1 }, &HELD);
    let first_read = Event::Seeded {
        id: slot_follow(&began),
        since: 0,
        height: 2,
        entries: Vec::new(),
        after: Seeding::Load,
    };
    let read = at(&first_read, &HELD);
    assert_eq!(slot_follow(&read), slot_follow(&began));
    assert_eq!(read.sent, sends_on());
}

#[test]
fn a_computer_sends_on_what_is_held_as_whom_it_answers_changes_and_follows_that_again() {
    let changed = followed_trait::mock::moved(whom::FOLLOWED);
    let heard = at(&changed, &HELD);
    assert_eq!(heard.sent, sends_on());
    slot_follow(&heard);
    let with_none_held = at(&changed, &[]);
    slot_follow(&with_none_held);
    assert!(with_none_held.sent.is_empty());
}
