//! A program hands its owned keys' records to another: the giver offers them as itself, the
//! taker takes each onto a key of its own with its owner, policy and kind, and the giver's key is
//! then free to go.
use ::program::{AccountNumber, Error, ExecCtx, MockChain, Program, QueryCtx, Reply as Wanted};

use super::{ADA, ask, by, chain};
use crate::*;

#[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
enum Handing {
    Write(String),
    Delete(String),
    AsItself(Op),
    Relay(AccountNumber, Op),
}

fn hands(ctx: &ExecCtx, op: Handing) -> Result<(), Error> {
    match op {
        Handing::Write(key) => ctx.set_with(key, b"v".to_vec(), Some("test.kept")),
        Handing::Delete(key) => ctx.delete(key),
        Handing::AsItself(op) => {
            ctx.emit(PROGRAM, &op, Wanted::None);
        }
        Handing::Relay(account, op) => {
            ctx.emit_as(account, PROGRAM, &op, Wanted::None);
        }
    }
    Ok(())
}

struct Giver;

impl Program for Giver {
    const NAME: &'static str = "giver";
    const OWNS: &'static [::program::owns::Owns] = &[::program::owns::Owns {
        kind: "test.kept",
        table: "",
        called: &[],
    }];
    type Op = Handing;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: Handing) -> Result<(), Error> {
        hands(ctx, op)
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Taker;

impl Program for Taker {
    const NAME: &'static str = "taker";
    const OWNS: &'static [::program::owns::Owns] = &[::program::owns::Owns {
        kind: "test.kept",
        table: "",
        called: &[],
    }];
    type Op = Handing;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: Handing) -> Result<(), Error> {
        hands(ctx, op)
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn handing() -> MockChain {
    let mut chain = chain();
    chain.seat::<Giver>("giver");
    chain.seat::<Taker>("taker");
    chain.register("giver", 102);
    chain.register("taker", 103);
    chain
}

fn send(chain: &MockChain, who: &str, program: &str, op: Handing) -> Result<(), Error> {
    chain.submit(by(who), program, &op).map(drop)
}

fn as_itself(chain: &MockChain, program: &str, op: Op) -> Result<(), Error> {
    send(chain, "ada", program, Handing::AsItself(op))
}

fn offer() -> Op {
    Op::Offer { to: "taker".into() }
}

fn take(key: &str) -> Op {
    Op::Take {
        from: "giver".into(),
        keys: vec![(key.as_bytes().to_vec(), format!("t/{key}").into_bytes())],
    }
}

fn record_at(chain: &MockChain, program: &str, key: &[u8]) -> Option<Record> {
    let query = Query::Record {
        program: program.into(),
        key: key.to_vec(),
    };
    let Reply::Record(record) = ask(chain, query) else {
        panic!("Record answers a record")
    };
    record
}

#[test]
fn a_taken_record_keeps_its_owner_policy_and_kind_and_frees_the_givers_key() {
    let chain = handing();
    send(&chain, "ada", "giver", Handing::Write("k".into())).unwrap();
    let kept = record_at(&chain, "giver", b"k").expect("ada's write claims k");
    assert_eq!(kept.owner, ADA);
    let deleted_by_bob = send(&chain, "bob", "giver", Handing::Delete("k".into()));
    assert!(deleted_by_bob.is_err(), "ada's policy keeps bob off k");
    as_itself(&chain, "giver", offer()).unwrap();
    as_itself(&chain, "taker", take("k")).unwrap();
    assert_eq!(record_at(&chain, "giver", b"k"), None);
    assert_eq!(record_at(&chain, "taker", b"t/k"), Some(kept.clone()));
    let page = PageRequest::default();
    let Reply::Linked(linked) = ask(
        &chain,
        Query::Linked {
            policy: kept.policy,
            page,
        },
    ) else {
        panic!("Linked answers its items")
    };
    let taken = Linked {
        program: "taker".into(),
        key: b"t/k".to_vec(),
    };
    assert_eq!(linked.items, [taken]);
    send(&chain, "bob", "giver", Handing::Delete("k".into())).unwrap();
}

#[test]
fn only_what_a_giver_offered_as_itself_is_taken() {
    let chain = handing();
    send(&chain, "ada", "giver", Handing::Write("k".into())).unwrap();
    assert!(
        as_itself(&chain, "taker", take("k")).is_err(),
        "nothing was offered"
    );
    let relayed_offer = send(&chain, "ada", "giver", Handing::Relay(1, offer()));
    assert!(
        relayed_offer.is_err(),
        "an offer relayed as ada is not the giver's own"
    );
    as_itself(&chain, "giver", offer()).unwrap();
    let relayed_take = send(&chain, "ada", "taker", Handing::Relay(1, take("k")));
    assert!(
        relayed_take.is_err(),
        "a take relayed as ada is not the taker's own"
    );
    as_itself(&chain, "giver", Op::Withdraw { to: "taker".into() }).unwrap();
    assert!(
        as_itself(&chain, "taker", take("k")).is_err(),
        "a withdrawn offer takes nothing"
    );
    assert!(record_at(&chain, "giver", b"k").is_some());
    as_itself(&chain, "taker", take("unrecorded")).unwrap();
}

#[test]
fn a_record_is_never_taken_onto_a_key_recorded_already() {
    let chain = handing();
    send(&chain, "ada", "giver", Handing::Write("k".into())).unwrap();
    send(&chain, "bob", "taker", Handing::Write("t/k".into())).unwrap();
    as_itself(&chain, "giver", offer()).unwrap();
    assert!(as_itself(&chain, "taker", take("k")).is_err());
    assert_eq!(
        record_at(&chain, "giver", b"k").map(|kept| kept.owner),
        Some(ADA)
    );
}
