//! Ops sent to an account nobody is at, or by one who took them for another: what is refused, and
//! what the sender is told.
use identity_contract::{Kind, Profile};

use super::*;

const VALSET: u64 = 60;
const GUEST: u64 = 61;
const NOBODY: u64 = 62;

fn town() -> Line {
    let line = Line::default();
    let profile = |number, name: &str, kind| Profile {
        number,
        name: name.into(),
        kind,
    };
    let people = vec![
        profile(ADA, "Ada", Kind::User),
        profile(BO, "Bo", Kind::User),
        profile(CY, "Cy", Kind::User),
        profile(VALSET, "valset", Kind::System("valset".into())),
        profile(
            GUEST,
            "Gail",
            Kind::Foreign {
                link: 1,
                account: 9,
            },
        ),
    ];
    line.store.identity(Roster::from(people));
    line
}

fn invite(accounts: &[u64]) -> Op {
    Op::Invite {
        call: CALL.into(),
        accounts: accounts.to_vec(),
    }
}

#[test]
fn a_ring_nobody_would_hear_is_refused_by_name_and_rings_no_one_else() {
    let mut line = town();
    let start = Op::Start {
        call: CALL.into(),
        invited: vec![BO, VALSET, NOBODY],
    };
    let before = line.state();
    let refused = line.send(ADA, start).expect_err("nobody at two of them");
    assert_eq!(refused.code, code::INVALID_INPUT);
    let identity = MockHost::role(abi::role::IDENTITY);
    assert_eq!(
        refused.message,
        format!(
            "nobody was rung: valset (account 60) is no person's and no agent's account, so nobody answers a call there, and there is no account 62. Look up whom you mean by name with {identity}'s query Named, and send this again with the number it answers"
        )
    );
    assert_eq!(line.state(), before);

    line.start(ADA, &[BO]);
    let started = line.state();
    assert_eq!(line.refused(ADA, invite(&[VALSET])), code::INVALID_INPUT);
    assert_eq!(
        line.refused(ADA, invite(&[CY, NOBODY])),
        code::INVALID_INPUT
    );
    assert_eq!(line.state(), started);
}

#[test]
fn a_linked_networks_guest_is_rung() {
    let mut line = town();
    line.start(ADA, &[GUEST]);
    assert_eq!(line.ringing(GUEST), [CALL]);
}

#[test]
fn one_who_leaves_is_told_that_they_left_and_who_is_still_in_it() {
    let mut line = town();
    line.start(ADA, &[BO, CY]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.ok(CY, Op::Join { call: CALL.into() });
    let left = |line: &mut Line, who| {
        line.ok(who, Op::Leave { call: CALL.into() });
        abi::decode::<String>(&line.store.borrow().output).expect("Leave answers in words")
    };
    assert_eq!(
        left(&mut line, ADA),
        "you, account 1, are out of call call-1. Leave takes out its sender alone, so still in it are account 2, account 3. Its caller, account 1, takes one of them out with TakeOut"
    );
    line.ok(
        ADA,
        Op::TakeOut {
            call: CALL.into(),
            account: BO,
        },
    );
    assert_eq!(line.call().joined, [CY]);
    assert_eq!(
        left(&mut line, CY),
        "you, account 3, are out of call call-1, and it is over"
    );
}
