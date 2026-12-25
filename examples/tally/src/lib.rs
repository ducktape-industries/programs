//! tally: one count anyone adds to, kept per account and in total. Its view, tally-view, reads and
//! writes it through tally-contract.
#[cfg(test)]
mod tests;

use program::schema::{Calls, Table};
use program::tools::Tools;
use program::{AccountNumber, Error, ExecCtx, Program, QueryCtx, invalid};
use store::{Item, Map};
pub use tally_contract::*;

const TOTAL: Item<u64> = Item::new("total");
const ADDED: Map<AccountNumber, u64> = Map::new("added/");

pub struct Tally;

impl Program for Tally {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const TABLES: &'static [Table] = &[TOTAL.table(), ADDED.table()];
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    fn calls() -> Option<Calls> {
        program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let account = ctx.sender_account()?;
        match op {
            Op::Add { by } => add(ctx, account, by),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Total => Reply::Total(TOTAL.get(ctx)?.unwrap_or(0)),
            Query::Added { account } => Reply::Added(ADDED.get(ctx, &account)?.unwrap_or(0)),
        })
    }
}

fn add(ctx: &ExecCtx, account: AccountNumber, by: u64) -> Result<(), Error> {
    let overflow = || invalid(format!("adding {by} would overflow the count"));
    let total = TOTAL
        .get(ctx)?
        .unwrap_or(0)
        .checked_add(by)
        .ok_or_else(overflow)?;
    let added = ADDED
        .get(ctx, &account)?
        .unwrap_or(0)
        .checked_add(by)
        .ok_or_else(overflow)?;
    TOTAL.put(ctx, &total);
    ADDED.put(ctx, &account, &added);
    ctx.set_return_data(program::abi::encode(&total));
    Ok(())
}
