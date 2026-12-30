// A network that answers its own accounts and computers alone, as the validators role says: an
// account there takes an invite.
use ::program::closed::{Read, Reply as Policy};
use abi::kernel::validators::QueryPolicy;

use super::invites::{INVITE, used_by};
use super::*;

pub(super) fn answers(store: &MockHost, policy: QueryPolicy) {
    let valset = move |_: Env, asked: &[u8]| {
        assert_eq!(abi::decode::<Read>(asked).unwrap(), Read::QueryPolicy);
        Ok(abi::encode(&Policy::QueryPolicy(policy)))
    };
    let role = MockHost::role(abi::role::VALIDATORS);
    let mut state = store.borrow_mut();
    state.siblings.insert(role, Box::new(valset));
}

#[test]
fn a_closed_network_makes_an_account_for_a_key_that_brings_an_invite_alone() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let invite = Op::Invite {
        key: INVITE.to_vec(),
    };
    run(&store, &signed(&store, ALICE), invite).unwrap();
    answers(&store, QueryPolicy::Closed);
    let uninvited = Op::Create {
        name: "Bob".into(),
        scheme: Scheme::Ed25519,
    };
    let bob = signed(&store, BOB);
    assert_eq!(refused(&store, &bob, uninvited).code, code::UNAUTHORIZED);
    let invited = Op::CreateInvited {
        name: "Bob".into(),
        scheme: Scheme::Ed25519,
        invite: INVITE.to_vec(),
        proof: used_by(BOB),
    };
    let number = run(&store, &bob, invited).unwrap();
    assert_eq!(get(&store, number).card.name, "Bob");
}
