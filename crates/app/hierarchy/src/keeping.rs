//! What a program whose resources may sit in a Personal Workspace asks of the program filling the
//! hierarchy role, by each resource's address: whom it is kept for, whether this query's reader
//! sees it, whether this op's sender may change it, and the hooks it names once.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unauthorized, unexpected_reply};
use borsh::BorshSerialize;
use identity_contract::ReadingAccount as _;
use store::PageResponse;

use crate::{Child, Hooks, Op, Query, ROLE, Reply, Tags};

pub fn keepers(ctx: &QueryCtx, addresses: &[String]) -> Result<Vec<Option<AccountNumber>>, Error> {
    let Ok(workspace) = ctx.env().role(ROLE).cloned() else {
        return Ok(vec![None; addresses.len()]);
    };
    let children = (addresses.iter())
        .map(|address| Child::Entry(address.clone()))
        .collect();
    match ctx.query::<Query, Reply>(&workspace, &Query::Kept { children })? {
        Reply::Kept(kept) => Ok(kept.into_iter().map(|(_, owner)| owner).collect()),
        other => Err(unexpected_reply(&workspace, "Kept", &other)),
    }
}

pub fn keeper(ctx: &QueryCtx, address: &str) -> Result<Option<AccountNumber>, Error> {
    Ok(keepers(ctx, &[address.to_owned()])?
        .into_iter()
        .next()
        .flatten())
}

pub fn shown(ctx: &QueryCtx, addresses: &[String]) -> Result<Vec<bool>, Error> {
    let keepers = keepers(ctx, addresses)?;
    let any_kept = keepers.iter().any(Option::is_some);
    if !any_kept {
        return Ok(vec![true; addresses.len()]);
    }
    let reading = ctx.reading()?;
    Ok(keepers
        .into_iter()
        .map(|keeper| reading.sees(keeper))
        .collect())
}

pub fn is_shown(ctx: &QueryCtx, address: &str) -> Result<bool, Error> {
    Ok(shown(ctx, &[address.to_owned()])?
        .into_iter()
        .all(|shown| shown))
}

pub fn reads(ctx: &QueryCtx, address: &str) -> Result<(), Error> {
    match is_shown(ctx, address)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "{address} sits in another account's Personal Workspace: its owner alone reads it"
        ))),
    }
}

pub fn only_shown<T>(
    ctx: &QueryCtx,
    mut rows: PageResponse<T>,
    address_of: impl Fn(&T) -> String,
) -> Result<PageResponse<T>, Error> {
    let addresses: Vec<String> = rows.items.iter().map(&address_of).collect();
    let shown = shown(ctx, &addresses)?;
    rows.items = (rows.items.into_iter().zip(shown))
        .filter_map(|(row, shown)| shown.then_some(row))
        .collect();
    Ok(rows)
}

pub fn changes(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let kept_for_another = keeper(ctx, address)?.is_some_and(|owner| owner != by);
    if kept_for_another {
        return Err(unauthorized(format!(
            "{address} sits in another account's Personal Workspace: its owner alone changes it"
        )));
    }
    Ok(())
}

pub fn keep(
    ctx: &ExecCtx,
    alone: &impl BorshSerialize,
    alone_reply: &impl BorshSerialize,
    kept: &impl BorshSerialize,
) {
    let tag = |bytes: Vec<u8>| bytes[0];
    let hooks = Hooks {
        alone: Tags {
            query: tag(abi::encode(alone)),
            reply: tag(abi::encode(alone_reply)),
        },
        kept: tag(abi::encode(kept)),
    };
    crate::tell_the_workspace(ctx, &Op::Keep { hooks });
}

pub fn told_by_the_workspace(ctx: &ExecCtx) -> Result<(), Error> {
    let workspace = ctx.env().role(ROLE)?.clone();
    match ctx.sent_by_program(&workspace)? {
        true => Ok(()),
        false => Err(unauthorized(
            "Kept comes from the program filling the hierarchy role",
        )),
    }
}
