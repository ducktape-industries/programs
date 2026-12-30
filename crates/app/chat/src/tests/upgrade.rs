//! A network that comes to this code from an old one: refused while its chat still keeps messages
//! itself, what it kept of rooms where nothing was ever said goes, and so do seats nobody can read.
use ::program::{BlobId, MockChain, Origin, code};
use store::KeyCodec;

use super::create;
use crate::state::SEAT_COUNTS;
use crate::{Op, PageRequest, PostPolicy, Principal, Query, Reply};

const OLDER: BlobId = BlobId::Sha256([1; 32]);

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_role::mock::answer_identity(&chain);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register("access", 907);
    chain.register(crate::PROGRAM, 906);
    chain.register(conversations::PROGRAM, 905);
    chain.hold(b"ada", 1);
    chain.init(crate::PROGRAM, &()).unwrap();
    chain
}

fn keeps(chain: &MockChain, row: &str) {
    let state = &mut chain.host(crate::PROGRAM).borrow_mut().state;
    state.insert(row.as_bytes().to_vec(), vec![1]);
}

fn lets_go(chain: &MockChain, row: &str) {
    let state = &mut chain.host(crate::PROGRAM).borrow_mut().state;
    state.remove(row.as_bytes());
}

fn stands(chain: &MockChain, row: &str) -> bool {
    let state = &chain.host(crate::PROGRAM).borrow().state;
    state.contains_key(row.as_bytes())
}

fn by_ada(chain: &MockChain, op: &Op) {
    let ada = Origin::Signed(b"ada".to_vec());
    chain.submit(ada, crate::PROGRAM, op).unwrap();
}

fn upgraded_to_the_end(chain: &MockChain) {
    chain.upgrade(crate::PROGRAM, OLDER).unwrap();
    for _ in 0..40 {
        by_ada(chain, &Op::CarryOn);
    }
}

#[test]
fn a_network_whose_chat_still_keeps_messages_goes_on_with_the_code_that_hands_them_over() {
    for row in ["head/general", "emoji/goose", "handed-through"] {
        let chain = chain();
        keeps(&chain, row);
        let refused = chain.upgrade(crate::PROGRAM, OLDER).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE, "{row}: {refused}");
        assert!(stands(&chain, row));
        lets_go(&chain, row);
        chain.upgrade(crate::PROGRAM, OLDER).unwrap();
    }
}

#[test]
fn what_an_old_chat_kept_of_a_room_where_nothing_was_said_goes() {
    let chain = chain();
    let rows = ["listener/quiet", "mls-group/quiet", "watching/harness"];
    for row in rows {
        keeps(&chain, row);
    }
    upgraded_to_the_end(&chain);
    for row in rows {
        assert!(!stands(&chain, row), "{row}");
    }
}

fn general(chain: &MockChain) -> (Vec<Principal>, Vec<u64>) {
    let members = Query::Members {
        channel_id: "general".into(),
        page: PageRequest::every(),
    };
    let Reply::Members(seats) = chain.query(crate::PROGRAM, &members).unwrap() else {
        panic!("members answers seats");
    };
    let counts = Query::MemberCounts {
        channel_ids: vec!["general".into()],
    };
    let Reply::MemberCounts(counts) = chain.query(crate::PROGRAM, &counts).unwrap() else {
        panic!("member_counts answers counts");
    };
    let sit = seats.items.into_iter().map(|seat| seat.principal);
    (sit.collect(), counts)
}

#[test]
fn a_seat_kept_under_the_id_of_another_network_stops_no_walk_and_no_reader() {
    let chain = chain();
    by_ada(&chain, &create("general", PostPolicy::Open));
    let of_another_network = (String::from("general"), 2u8, [0x7cu8; 32], 20u64);
    let seat = [b"member/", of_another_network.key_bytes().as_slice()].concat();
    let count = SEAT_COUNTS.key(&"general".to_owned());
    {
        let state = &mut chain.host(crate::PROGRAM).borrow_mut().state;
        state.insert(seat.clone(), vec![2]);
        state.insert(count, abi::encode(&2u64));
    }
    upgraded_to_the_end(&chain);
    assert_eq!(general(&chain), (vec![super::ADA], vec![1]));
    let state = &chain.host(crate::PROGRAM).borrow().state;
    assert!(!state.contains_key(&seat));
    assert_eq!(state.get(b"seated-person-noted".as_slice()), Some(&vec![1]));
}
