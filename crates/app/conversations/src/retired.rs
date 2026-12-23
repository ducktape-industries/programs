//! The rows conversations kept while it decided whose turn a message was, before harness owned
//! the turn, read only to let them go: RetireTurns removes a bounded page a block and books the
//! next page while a row is left, then the counter its owed lines were numbered by.
use ::program::{Error, ExecCtx, Principal, Reply, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, PageRequest};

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

fn first(left: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(left),
    }
}

pub(crate) fn retire_turns(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    match retire_page(ctx, limit)? {
        true => next_block(ctx, &crate::Op::RetireTurns { limit }),
        false => Ok(()),
    }
}

pub(crate) fn retire_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid(
            "retiring the turn's rows needs a nonzero page limit",
        ));
    }
    let mut left = limit;
    for (key, _) in TURNS.range(ctx, &first(left))?.items {
        TURNS.remove(ctx, &key);
        left -= 1;
    }
    if left > 0 {
        for (key, _) in LAST_RESPONDERS.range(ctx, &first(left))?.items {
            LAST_RESPONDERS.remove(ctx, &key);
            left -= 1;
        }
    }
    if left > 0 {
        for (key, _) in OWED.range(ctx, &first(left))?.items {
            OWED.remove(ctx, &key);
            left -= 1;
        }
    }
    if left > 0 {
        for (key, _) in OWED_AT.range(ctx, &first(left))?.items {
            OWED_AT.remove(ctx, &key);
            left -= 1;
        }
    }
    if left > 0 {
        for (key, _) in ANSWERING.range(ctx, &first(left))?.items {
            ANSWERING.remove(ctx, &key);
            left -= 1;
        }
    }
    if left > 0 {
        ctx.delete(OWED_NEXT.key());
    }
    Ok(left == 0)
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
