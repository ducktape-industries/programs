//! What an upgrade does with the rows earlier builds kept: those before connect kept the reader keys its
//! connections gave asked identity for them as a connection ended, so every key identity holds for an
//! account connect runs becomes connect's own, a page of accounts a run.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
use identity_contract::{Query, Reply};
use identity_role::{Which, ask};
use moves::Move;

use crate::rules::own;
use crate::state::READERS;
use crate::{AccountNumber, Op, PageRequest};

const ACCOUNTS: u64 = 20;

pub(crate) const MOVES: &[Move] =
    &[Move::new("reader keys of the connections that stand", take_over).into(&[READERS.table()])];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}

/// The earlier builds asked today's identity by its name, so where another fills the role there is nothing
/// of theirs to take over.
fn take_over(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    if identity != identity_contract::PROGRAM {
        return Ok(None);
    }
    let run_here = ask::Find {
        which: Which::RunBy(own(ctx)),
        page: PageRequest::resume(after, ACCOUNTS),
    };
    let found = ctx.ask_role(run_here)?.accounts;
    for account in found.items.iter().filter_map(|account| account.read()) {
        for key in keys_of(ctx, &identity, account.number)? {
            READERS.insert(ctx, &(account.number, key));
        }
    }
    Ok(found.next)
}

fn keys_of(
    ctx: &QueryCtx,
    identity: &ProgramId,
    account: AccountNumber,
) -> Result<Vec<Vec<u8>>, Error> {
    let mut page = PageRequest::every();
    let mut keys = Vec::new();
    loop {
        let asked = Query::ReaderKeys {
            account,
            page: page.clone(),
        };
        let read = match ctx.query::<Query, Reply>(identity, &asked)? {
            Reply::ReaderKeys(read) => read,
            other => return Err(unexpected_reply(identity, "ReaderKeys", &other)),
        };
        keys.extend(read.items.into_iter().map(|held| held.key));
        if read.next.is_none() {
            return Ok(keys);
        }
        page.after = read.next;
    }
}
