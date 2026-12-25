//! The rows conversations kept while it decided whose turn a message was, before harness owned
//! the turn, kept only to let them go: an upgrade's walk clears them a bounded page a block, and
//! RetireTurns sets it going again.
use ::program::{Error, ExecCtx, Principal, Reply, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map};

use crate::{AccountNumber, Address};

type RootKey = String;
type Seq = u64;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Owed {
    root_key: String,
    seq: u64,
    discussion: Option<u64>,
    in_room: bool,
    at: Address,
    message_id: String,
    author: Principal,
}

pub const LAST_RESPONDERS: Map<(RootKey, Option<Seq>), (AccountNumber, Seq)> =
    Map::new("last-responder/");
pub const TURNS: Map<(RootKey, Seq), Vec<AccountNumber>> = Map::new("turn/");
pub const OWED_NEXT: Item<u64> = Item::new("owed-next");
pub const OWED: Map<(AccountNumber, u64), Owed> = Map::new("owed/");
pub const OWED_AT: Map<(RootKey, RootKey, Seq, AccountNumber), u64> = Map::new("owed-at/");
pub const ANSWERING: Map<(RootKey, Option<Seq>, AccountNumber), u64> = Map::new("answering/");

pub(crate) const TABLES: &[&str] = &[
    TURNS.prefix(),
    LAST_RESPONDERS.prefix(),
    OWED.prefix(),
    OWED_AT.prefix(),
    ANSWERING.prefix(),
    OWED_NEXT.table().name,
];

pub(crate) fn retire_turns(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "retiring the turn's rows needs a nonzero page limit",
        ));
    }
    crate::upgrade::carry_on(ctx)
}

pub(crate) fn next_block(ctx: &ExecCtx, op: &crate::Op) -> Result<(), Error> {
    let env = ctx.env();
    let next = scheduler_contract::Op::Schedule {
        height: env.height + 1,
        target: env.program.clone(),
        payload: abi::encode(op),
    };
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &next, Reply::Wanted);
    Ok(())
}
