// Code that needs a protocol version is scheduled only for a block that runs it.

use ::program::since::SECTION;
use valset_contract::protocol::{Activation, Founding, Upgrade};
use valset_contract::{Motion, QueryPolicy};

use super::*;

const UPGRADED: u64 = 9;
const NEXT: u64 = 3;

fn upgrading(store: &MockHost) {
    let valset = MockHost::default();
    let genesis = valset::Genesis {
        validators: vec![valset::Member {
            key: vec![VALIDATOR; 32],
            address: None,
            halo: "validator.example.org:9100".into(),
        }],
        member_cap: 4,
        queries: QueryPolicy::Signed,
    };
    let founding = Founding {
        genesis: [1; 32],
        epoch_length: 4,
        version: abi::began::FIRST,
    };
    let root = MockHost::env(valset::PROGRAM).root();
    valset::Valset::init(&valset.exec(root), &abi::encode(&(genesis, founding))).unwrap();
    let upgrade = Upgrade {
        previous: Activation {
            version: abi::began::FIRST,
            from: 0,
        },
        next: Activation {
            version: NEXT,
            from: UPGRADED,
        },
    };
    let voter = MockHost::env(valset::PROGRAM).signed(vec![VALIDATOR; 32], None);
    let vote = valset::Op::Vote(Motion::Upgrade(upgrade));
    valset::Valset::execute(&valset.exec(Env { height: 1, ..voter }), vote).unwrap();
    store.sibling::<valset::Valset>(MockHost::role(abi::role::VALIDATORS), &valset);
}

#[test]
fn code_is_scheduled_only_for_a_block_whose_protocol_it_runs_on() {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store);
    let needing = |version: u64| {
        let code = module(SECTION, &abi::encode(&version));
        readable(&store, &blobs, &code)
    };
    let set = |height, code| schedule(&store, height, Change::Set(entry("boot", code)));
    let newer = needing(NEXT);
    let early = set(UPGRADED - 1, newer).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE, "{}", early.message);
    assert!(
        early.message.contains("needs protocol 3"),
        "{}",
        early.message
    );
    set(UPGRADED, newer).unwrap();
    let unvoted = set(UPGRADED + 1, needing(NEXT + 1)).unwrap_err();
    assert_eq!(unvoted.code, code::WRONG_STATE, "{}", unvoted.message);
}

#[test]
fn code_that_states_no_need_asks_the_validators_nothing() {
    let (store, blobs) = founded_with_blobs();
    let older = readable(&store, &blobs, &module("ducktape.other", &[]));
    schedule(&store, 5, Change::Set(entry("boot", older))).unwrap();
}
