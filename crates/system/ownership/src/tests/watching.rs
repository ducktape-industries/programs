//! A program built before the trait `resource` told it is told of each key of its own that is handed over
//! by a message opening with the bytes its `Watch` named. What it does with the message never undoes the
//! hand-over.
use ::program::{
    AccountNumber, Error, ExecCtx, MockChain, Program, QueryCtx, Reply as Wanted, code, invalid,
};
use store::Item;

use super::{ADA, BOB, act, ask, by, chain};
use crate::*;

#[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
enum Shelving {
    Write(String),
    Send(Op),
    Relay(AccountNumber, Op),
    Hear(KeyEvent),
    Refuse(KeyEvent),
}

const HEAR: u8 = 3;
const REFUSE: u8 = 4;

const HEARD: Item<Vec<KeyEvent>> = Item::new("heard");

struct Shelf;

impl Program for Shelf {
    const NAME: &'static str = "shelf";
    const OWNS: &'static [::program::owns::Owns] = &[::program::owns::Owns {
        kind: "test.kept",
        table: "",
        called: &[],
    }];
    type Op = Shelving;
    type Query = ();
    type Reply = Vec<KeyEvent>;

    fn execute(ctx: &ExecCtx, op: Shelving) -> Result<(), Error> {
        match op {
            Shelving::Write(key) => ctx.set_with(key, b"v".to_vec(), Some("test.kept")),
            Shelving::Send(op) => {
                ctx.emit(PROGRAM, &op, Wanted::None);
            }
            Shelving::Relay(account, op) => {
                ctx.emit_as(account, PROGRAM, &op, Wanted::None);
            }
            Shelving::Hear(event) => {
                let mut heard = HEARD.get(ctx)?.unwrap_or_default();
                heard.push(event);
                HEARD.put(ctx, &heard);
            }
            Shelving::Refuse(_) => return Err(invalid("not this one")),
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<KeyEvent>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

fn shelved() -> MockChain {
    let mut chain = chain();
    chain.seat::<Shelf>("shelf");
    chain.register("shelf", 102);
    chain
        .submit(by("ada"), "shelf", &Shelving::Write("k/one".into()))
        .unwrap();
    chain
}

fn watch(chain: &MockChain, deliver: Vec<u8>) {
    let op = Shelving::Send(Op::Watch { deliver });
    chain.submit(by("ada"), "shelf", &op).unwrap();
}

fn hand(chain: &MockChain, who: &str, to: Party) {
    let transfer = Op::Transfer {
        program: "shelf".into(),
        key: b"k/one".to_vec(),
        to,
    };
    act(chain, who, &transfer).unwrap();
}

fn heard(chain: &MockChain) -> Vec<KeyEvent> {
    chain.query("shelf", &()).unwrap()
}

fn watching(chain: &MockChain) -> Option<Vec<u8>> {
    let asked = Query::Watching {
        program: "shelf".into(),
    };
    let Reply::Watching(deliver) = ask(chain, asked) else {
        panic!("Watching answers the bytes")
    };
    deliver
}

fn owner(chain: &MockChain) -> Party {
    let asked = Query::Record {
        program: "shelf".into(),
        key: b"k/one".to_vec(),
    };
    let Reply::Record(Some(record)) = ask(chain, asked) else {
        panic!("the shelf's key is recorded")
    };
    record.owner
}

#[test]
fn a_watching_program_is_told_of_each_key_handed_over_until_it_stops() {
    let chain = shelved();
    hand(&chain, "ada", BOB);
    assert_eq!((watching(&chain), heard(&chain)), (None, vec![]));
    watch(&chain, vec![HEAR]);
    assert_eq!(watching(&chain), Some(vec![HEAR]));
    hand(&chain, "bob", ADA);
    let key = b"k/one".to_vec();
    assert_eq!(heard(&chain), [KeyEvent::Transferred { key }]);
    watch(&chain, vec![]);
    assert_eq!(watching(&chain), None);
    hand(&chain, "ada", BOB);
    assert_eq!(heard(&chain).len(), 1);
}

#[test]
fn a_refusal_of_what_it_is_told_leaves_the_key_handed_over() {
    let chain = shelved();
    watch(&chain, vec![REFUSE]);
    hand(&chain, "ada", BOB);
    assert_eq!((owner(&chain), heard(&chain)), (BOB, vec![]));
}

#[test]
fn a_program_watches_only_as_itself() {
    let chain = shelved();
    let watch = || Op::Watch {
        deliver: vec![HEAR],
    };
    let by_a_person = act(&chain, "ada", &watch()).unwrap_err();
    let relayed = Shelving::Relay(1, watch());
    let relayed = chain.submit(by("ada"), "shelf", &relayed).unwrap_err();
    assert_eq!([by_a_person.code, relayed.code], [code::UNAUTHORIZED; 2]);
    assert_eq!(watching(&chain), None);
}

#[test]
fn a_renamed_program_is_told_under_its_new_id() {
    let mut chain = shelved();
    watch(&chain, vec![HEAR]);
    super::renamed(&mut chain, &[("shelf", "o/shelf")]);
    assert_eq!(watching(&chain), Some(vec![HEAR]));
    let asked = Query::Watching {
        program: "o/shelf".into(),
    };
    assert_eq!(ask(&chain, asked), Reply::Watching(Some(vec![HEAR])));
}
