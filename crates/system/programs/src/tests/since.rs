// Code that needs a protocol version is scheduled only for a block that runs it, and only where the
// kernel does not yet tell what landed does a change book a run that takes it in.

use ::program::since::SECTION;
use abi::version::Version;
use valset::protocol::{Activation, Founding, Upgrade};
use valset::{Motion, QueryPolicy};

use super::*;

pub(super) const UPGRADED: u64 = 9;
const NEXT: u64 = 3;

pub(super) fn upgrading(store: &MockHost, version: u64) {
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
            version,
            from: UPGRADED,
        },
    };
    let voter = MockHost::env(valset::PROGRAM).signed(vec![VALIDATOR; 32], None);
    let vote = valset::Op::Vote(Motion::UpgradeVouched(upgrade));
    valset::Valset::execute(&valset.exec(Env { height: 1, ..voter }), vote).unwrap();
    store.sibling::<valset::Valset>(MockHost::role(abi::role::VALIDATORS), &valset);
}

#[test]
fn code_is_scheduled_only_for_a_block_whose_protocol_it_runs_on() {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, NEXT);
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
fn code_that_states_no_need_is_scheduled_where_the_validators_answer_nothing() {
    let (store, blobs) = founded_with_blobs();
    store
        .borrow_mut()
        .siblings
        .remove(&MockHost::role(abi::role::VALIDATORS));
    let older = readable(&store, &blobs, &module("ducktape.other", &[]));
    schedule(&store, 5, Change::Set(entry("boot", older))).unwrap();
}

#[test]
fn a_change_books_the_run_that_takes_it_in_only_where_the_kernel_does_not_tell() {
    let (store, code) = founded();
    upgrading(&store, Version::Told as u64);
    for height in [UPGRADED - 1, UPGRADED] {
        store.take_emissions();
        let new = entry(&format!("o/at-{height}"), code);
        schedule(&store, height, Change::Set(new)).unwrap();
        let booked = store.take_emissions().len();
        assert_eq!(booked, usize::from(height < UPGRADED), "at {height}");
    }
}
