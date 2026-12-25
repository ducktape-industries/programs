//! Bounded retirement of legacy promise rows and their indexed callbacks, without completing work.
use scheduler_contract::Schedule as _;
use std::collections::BTreeSet;

use ::program::{Ctx, Error, ExecCtx, Range, code, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::AccountNumber;

pub(crate) const PROMISES: Map<u64, PromiseRow> = Map::new("promise/");
pub(crate) const PROMISING: Set<(AccountNumber, u64)> = Set::new("promising/");
pub(crate) const ASKING: Set<(AccountNumber, u64)> = Set::new("asking/");
pub(crate) const ENTRIES: Map<u64, u64> = Map::new("promise-entry/");
pub(crate) const COUNT: Item<u64> = Item::new("promise-count");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct PromiseRow {
    pub id: u64,
    pub owed_by: AccountNumber,
    pub asked_by: AccountNumber,
    pub thread: u64,
    pub channel: String,
    pub seq: u64,
    pub text: String,
    pub made: u64,
    pub due: u64,
    pub next: u64,
    pub closed: Option<PromiseClosed>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct PromiseClosed {
    pub height: u64,
    pub kept: bool,
    pub how: String,
}

fn scan(prefix: &str, after: Option<u64>, limit: u64) -> Range {
    let prefix = prefix.as_bytes();
    let mut range = Range::prefix(prefix).limit(limit.saturating_add(1));
    if let Some(after) = after {
        range.start = [prefix, &after.to_be_bytes(), &[0]].concat();
    }
    range
}

fn next_ids(ctx: &ExecCtx, after: Option<u64>, limit: u64) -> Result<(Vec<u64>, bool), Error> {
    let rows = PROMISES.scan(ctx, scan(PROMISES.prefix(), after, limit))?;
    let entries = ENTRIES.scan(ctx, scan(ENTRIES.prefix(), after, limit))?;
    let ids: BTreeSet<u64> = rows
        .iter()
        .map(|(id, _)| *id)
        .chain(entries.iter().map(|(id, _)| *id))
        .collect();
    let more = ids.len() as u64 > limit;
    Ok((ids.into_iter().take(limit as usize).collect(), more))
}

fn forget(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    ENTRIES.remove(ctx, &id);
    if let Some(row) = PROMISES.get(ctx, &id)? {
        PROMISING.remove(ctx, &(row.owed_by, id));
        ASKING.remove(ctx, &(row.asked_by, id));
        PROMISES.remove(ctx, &id);
    }
    Ok(())
}

fn uncounted_when_empty(ctx: &ExecCtx) -> Result<(), Error> {
    let promises = PROMISES.scan(ctx, scan(PROMISES.prefix(), None, 1))?;
    let entries = ENTRIES.scan(ctx, scan(ENTRIES.prefix(), None, 1))?;
    if promises.is_empty() && entries.is_empty() {
        ctx.delete(COUNT.key());
    }
    Ok(())
}

pub(crate) async fn retire(ctx: &Ctx, after: Option<u64>, limit: u64) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("retirement needs a nonzero page limit"));
    }
    let (ids, more) = next_ids(ctx, after, limit)?;
    for id in &ids {
        if let Some(entry) = ENTRIES.get(ctx, id)? {
            match ctx.cancel(entry).await {
                Err(error)
                    if matches!(error.code.as_str(), code::WRONG_STATE | code::NOT_FOUND) => {}
                cancelled => cancelled?,
            }
        }
        forget(ctx, *id)?;
    }
    let next = ids.last().copied().filter(|_| more);
    if next.is_none() {
        uncounted_when_empty(ctx)?;
    }
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}

pub(crate) fn retire_page(
    ctx: &ExecCtx,
    after: Option<u64>,
    limit: u64,
) -> Result<Option<u64>, Error> {
    let (ids, more) = next_ids(ctx, after, limit)?;
    for id in &ids {
        forget(ctx, *id)?;
    }
    let next = ids.last().copied().filter(|_| more);
    if next.is_none() {
        uncounted_when_empty(ctx)?;
    }
    Ok(next)
}
