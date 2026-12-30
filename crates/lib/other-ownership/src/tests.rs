//! The ownership role's suite on this second program, and the one group it knows.
use ownership_role::{Contract, Of, Party, WhichGroup, WhichMembers, ask};
use program::{ExecCtx, MockChain, MockHost, Origin};

use super::*;

#[test]
fn fills_the_ownership_role() {
    conformance::ownership::run::<Deeds>();
}

#[test]
fn answers_what_the_ownership_role_is_asked() {
    conformance::answers::<Contract, Deeds>();
}

struct Notes;

impl Program for Notes {
    const NAME: &'static str = "notes";
    const OWNS: &'static [program::owns::Owns] = &[program::owns::Owns {
        kind: "notes.note",
        table: "",
        called: &[],
    }];
    type Op = String;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, key: String) -> Result<(), Error> {
        ctx.set_with(key, b"kept".to_vec(), Some("notes.note"));
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[test]
fn the_accounts_it_is_founded_with_own_the_network_and_what_is_handed_to_them() {
    let ownership = MockHost::role(abi::role::OWNERSHIP);
    let mut chain = MockChain::founded(MockHost::roles());
    identity_role::mock::answer_identity(&chain);
    chain.seat::<Deeds>(ownership.clone());
    chain.seat::<Notes>("notes");
    for (key, account) in [("ada", 1), ("bea", 2), ("cy", 3)] {
        chain.hold(key.as_bytes(), account);
    }
    chain.init(&ownership, &vec![1u64, 2]).unwrap();
    let asked = |query: Query| -> Reply { chain.query(&ownership, &query).unwrap() };
    let owners = ask::GroupWith {
        of: WhichGroup::Owners,
        members: WhichMembers::All(store::PageRequest::first(10)),
    };
    let Reply::GroupWith(Some(owners)) = asked(owners.into()) else {
        panic!("a group owns the network")
    };
    let owners = owners.read().unwrap();
    assert_eq!(owners.members.items, [1, 2]);

    let by = |key: &str| Origin::Signed(key.into());
    let note = "n/plan".to_owned();
    chain.submit(by("cy"), "notes", &note).unwrap();
    let to = Party::Group(owners.id);
    let hand = Op::Transfer {
        program: "notes".into(),
        key: note.clone().into(),
        to: to.clone(),
    };
    chain.submit(by("cy"), ownership.clone(), &hand).unwrap();
    for owner in ["ada", "bea"] {
        chain.submit(by(owner), "notes", &note).unwrap();
    }
    assert!(chain.submit(by("cy"), "notes", &note).is_err());
    let lets = vec![2, 3];
    let of = Of::Item {
        program: "notes".into(),
        key: note.into(),
    };
    let Reply::Rule(Some(owned)) = asked(ask::Rule { of, lets }.into()) else {
        panic!("Rule answers whose it is")
    };
    let owned = owned.read().unwrap();
    assert_eq!((owned.owner, owned.lets), (to, vec![2]));
}
