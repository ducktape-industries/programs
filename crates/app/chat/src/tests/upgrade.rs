//! A network that comes to this code from an old one: refused while its chat still keeps messages
//! itself, and what it kept of rooms where nothing was ever said goes.
use ::program::{BlobId, MockChain, Origin, code};

use crate::Op;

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
    chain.upgrade(crate::PROGRAM, OLDER).unwrap();
    for _ in 0..40 {
        let ada = Origin::Signed(b"ada".to_vec());
        chain.submit(ada, crate::PROGRAM, &Op::CarryOn).unwrap();
    }
    for row in rows {
        assert!(!stands(&chain, row), "{row}");
    }
}
