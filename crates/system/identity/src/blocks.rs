//! Whom each account blocks: a program that delivers something from one account to another asks
//! here first, so every program refuses the same people.
use ::program::{Error, ExecCtx, QueryCtx, invalid};

use crate::refusals::no_account;
use crate::rules::{ACCOUNTS, acting};
use crate::tables::BLOCKS;
use crate::{AccountNumber, Card, PageRequest, PageResponse};

pub(crate) fn block(ctx: &ExecCtx, account: AccountNumber, blocked: bool) -> Result<(), Error> {
    let by = acting(ctx)?;
    if by == account {
        return Err(invalid("an account does not block itself"));
    }
    if !ACCOUNTS.has(ctx, &account) {
        return Err(no_account(account));
    }
    match blocked {
        true => BLOCKS.insert(ctx, &(by, account)),
        false => BLOCKS.remove(ctx, &(by, account)),
    }
    Ok(())
}

pub(crate) fn hold(ctx: &QueryCtx, pairs: &[(AccountNumber, AccountNumber)]) -> Vec<bool> {
    pairs.iter().map(|pair| BLOCKS.has(ctx, pair)).collect()
}

pub(crate) fn made_by(
    ctx: &QueryCtx,
    by: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<(AccountNumber, Card)>, Error> {
    let made = BLOCKS.range_of(ctx, &by, page)?;
    let carded = made.items.into_iter().map(|(_, account)| {
        let held = ACCOUNTS.get(ctx, &account)?;
        let held = held.ok_or_else(|| no_account(account))?;
        Ok((account, held.card))
    });
    Ok(PageResponse {
        items: carded.collect::<Result<_, Error>>()?,
        height: made.height,
        next: made.next,
    })
}

pub(crate) fn blocked_by(
    ctx: &QueryCtx,
    by: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let blocked = BLOCKS.range_of(ctx, &by, page)?;
    Ok(blocked.map(|(_, account)| account))
}
