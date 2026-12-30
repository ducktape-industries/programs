//! The identity role's suite on this second program, and what whoever asks for a feature it leaves out is
//! told.
use identity_role::{Doing, Op as Asked};
use program::{MockHost, Origin, Principal, code};

use super::*;

struct Fixture;

impl conformance::identity::Fixture for Fixture {
    type Program = Roll;

    fn host(&self) -> MockHost {
        let host = MockHost::default();
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        host
    }
}

#[test]
fn fills_the_identity_role() {
    conformance::identity::run(&Fixture);
}

#[test]
fn answers_what_the_identity_role_is_asked() {
    conformance::answers::<identity_role::Contract, Roll>();
}

#[test]
fn what_it_leaves_out_is_refused_with_what_nobody_can_do_here() {
    let host = MockHost::default();
    let env = program::Env {
        origin: Origin::Signed(vec![1; 32]),
        sender: Some(Principal::Account(1)),
        ..MockHost::env("identity")
    };
    let key = vec![7; 32];
    let what = Doing::Ops(Vec::new());
    for (op, nobody_can) in [
        (
            Asked::Invite { key: key.clone() },
            "nobody comes in by an invite",
        ),
        (
            Asked::StopAsking { request: 1 },
            "no device joins an account by a code",
        ),
        (
            Asked::ActAs {
                account: 2,
                by: None,
                what,
            },
            "nobody can let somebody else act as them",
        ),
        (
            Asked::AgreeAheadTo { by: 2 },
            "whoever wants something of a person asks that person each time",
        ),
        (
            Asked::SetEphemeralKey { key, opens: None },
            "nothing here can be shown to somebody with no account",
        ),
    ] {
        let sent = program::execute::<Roll>(&host.exec(env.clone()), &abi::encode(&op));
        let refused = sent.unwrap_err();
        assert_eq!(refused.code, code::UNSUPPORTED, "{op:?}");
        assert!(refused.message.contains(nobody_can), "{op:?}: {refused}");
    }
    let asked = identity_role::Query::NodeInvite { key: vec![7; 32] };
    let answered = program::query::<Roll>(&host.query(env), &abi::encode(&asked));
    assert_eq!(answered.unwrap_err().code, code::UNSUPPORTED);
}

/// A program that refuses what counts by an account's guards goes on where this one fills the role.
#[test]
fn without_guards_every_key_of_an_account_counts() {
    let answers = |env: program::Env, asked: &[u8]| -> Result<Vec<u8>, Error> {
        let host = MockHost::default();
        program::query::<Roll>(&host.query(env), asked)?;
        Ok(host.take_response())
    };
    let host = MockHost::default();
    let roll = MockHost::role(abi::role::IDENTITY);
    host.borrow_mut().siblings.insert(roll, Box::new(answers));
    let key = vec![1; 32];
    let ctx = host.query(program::Env {
        origin: Origin::Signed(key.clone()),
        sender: Some(Principal::Account(1)),
        ..MockHost::env("poll")
    });
    identity_role::by_guard(&ctx).unwrap();
    assert!(identity_role::may_count(&ctx, 1, &key).unwrap());
}
