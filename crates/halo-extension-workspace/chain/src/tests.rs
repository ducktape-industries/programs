//! The workspace extension's MockChain parts: a harness that makes an agent's call and keeps what
//! it answered, and a blobs holding every code; `route` holds the tests.
use ::program::within::Sealed;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MockChain, Origin, Program, QueryCtx, Scheme};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_role::AccountNumber;
use store::Item;

use ::identity;

use crate::*;

mod by_trait;
mod given;
mod guards;
mod owners;
mod reach;
mod route;
mod two_writers;

const HARNESS: &str = "harness";
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Fake {
    CallAs(AccountNumber, Box<Op>),
    Carried(Carried),
    CallAsItself(Box<Op>),
    Asks(AccountNumber, Box<workspace_trait::Op>),
    SendOnAs(AccountNumber, Box<Op>),
}

const CARRIED: u8 = 1;

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");

struct Harness;

impl Program for Harness {
    const NAME: &'static str = HARNESS;
    type Op = Fake;
    type Query = ();
    type Reply = Answers;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Answers, Error> {
        Ok(ANSWERS.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Harness {
    async fn execute(ctx: Ctx, fake: Fake) -> Result<(), Error> {
        match fake {
            Fake::CallAs(agent, op) => called_as(ctx, agent, abi::encode(&*op)).await,
            Fake::Asks(agent, op) => {
                let asked = Sealed::of::<workspace_trait::Op>(&op).bytes();
                called_as(ctx, agent, asked).await
            }
            Fake::SendOnAs(agent, op) => {
                let name = b"sent on".to_vec();
                let op = abi::encode(&*op);
                let sent = pending_trait::sent_on(&ctx, &PROGRAM.to_owned(), name, &op);
                let sent = sent.expect("it is answered whole").bytes();
                called_as(ctx, agent, sent).await
            }
            Fake::CallAsItself(op) => {
                let answer = ctx.call_raw(PROGRAM, abi::encode(&*op)).await;
                let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
                answers.push(answer);
                ANSWERS.put(&ctx, &answers);
                Ok(())
            }
            Fake::Carried(carried) => {
                let Carried {
                    call,
                    agent,
                    program,
                    request,
                    ..
                } = carried;
                let said = format!("{call} {agent} {program} {request:?}");
                ctx.set_return_data(abi::encode(&CarriedAnswer::Answered(said)));
                Ok(())
            }
        }
    }
}

async fn called_as(ctx: Ctx, agent: AccountNumber, op: Vec<u8>) -> Result<(), Error> {
    let answer = ctx.call_raw_as(agent, PROGRAM, op).await;
    let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
    answers.push(answer);
    ANSWERS.put(&ctx, &answers);
    Ok(())
}

struct Blobs;

impl Program for Blobs {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        let blob::contract::Query::Held { .. } = query else {
            panic!("halo asks blobs only Held, not {query:?}");
        };
        Ok(blob::contract::Reply::Held(Some(blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: "program".into(),
            since: 0,
        })))
    }
}

fn user(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain
        .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}
