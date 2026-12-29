//! Who may read a secret: its owner and each account the owner picked. A pick lets an account have a
//! copy of the value, which a device of the owner's seals it; to take one off takes its copy.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found};

use crate::copies::taken_off;
use crate::following::PAGE;
use crate::noticed;
use crate::rules::stored;
use crate::state::{Name, READERS, READS, SECRETS};
use crate::{PageRequest, PageResponse, PageRows, RefRow, SecretRef, standing, vault};

enum Secrets {
    Own,
    Shared,
}

pub(crate) fn is_picked(ctx: &QueryCtx, name: &Name, account: AccountNumber) -> bool {
    READERS.has(ctx, &(name.0, name.1.clone(), account))
}

pub(crate) fn may_read(ctx: &QueryCtx, name: &Name, account: AccountNumber) -> Result<bool, Error> {
    let reads = is_picked(ctx, name, account) | (account == name.0);
    Ok(SECRETS.has(ctx, name) & reads)
}

/// The secrets an account may read, those it made before those others let it read.
pub(crate) fn reads_of(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Name>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("reads", account)))?;
    let parts = [(0u8, Secrets::Own), (1, Secrets::Shared)];
    listing.each(parts, |_, whose, page| match whose {
        Secrets::Own => Ok(SECRETS.range_of(ctx, &account, page)?.map(|(name, _)| name)),
        Secrets::Shared => Ok(READS
            .range_of(ctx, &account, page)?
            .map(|(_, owner, name)| (owner, name))),
    })
}

fn is_an_account(ctx: &QueryCtx, number: AccountNumber) -> Result<(), Error> {
    let asked = identity_contract::Query::Profile { number };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        identity_contract::Reply::Profile(Some(_)) => Ok(()),
        identity_contract::Reply::Profile(None) => Err(not_found(format!(
            "there is no account {number} to let read a secret"
        ))),
        _ => Err(invalid("identity answered Profile with another reply")),
    }
}

pub(crate) fn offer(ctx: &ExecCtx, name: Name, accounts: &[AccountNumber]) -> Result<(), Error> {
    stored(ctx, &name)?;
    let (owner, secret) = &name;
    for &account in accounts {
        if is_picked(ctx, &name, account) | (account == *owner) {
            continue;
        }
        is_an_account(ctx, account)?;
        READERS.insert(ctx, &(*owner, secret.clone(), account));
        READS.insert(ctx, &(account, *owner, secret.clone()));
        noticed::let_in(ctx, &name, account)?;
        standing::owes_now(ctx, *owner);
    }
    Ok(())
}

fn let_out(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let (owner, secret) = name.clone();
    let reader = (owner, secret.clone(), account);
    if !READERS.has(ctx, &reader) {
        return Ok(());
    }
    READERS.remove(ctx, &reader);
    READS.remove(ctx, &(account, owner, secret));
    taken_off(ctx, name, account)?;
    noticed::copy_came(ctx, &reader)?;
    noticed::let_out(ctx, name, account)
}

pub(crate) fn withdraw(ctx: &ExecCtx, name: Name, accounts: &[AccountNumber]) -> Result<(), Error> {
    for &account in accounts {
        let_out(ctx, &name, account)?;
    }
    vault::let_go_once_out(ctx, &name)
}

/// Lets the next page of a removed secret's readers out, and says whether there may be more.
pub(crate) fn let_out_page(ctx: &ExecCtx, name: &Name) -> Result<bool, Error> {
    let readers = READERS.scan(ctx, READERS.prefix_of(name).limit(PAGE))?;
    let left = readers.len() as u64 == PAGE;
    for (_, _, account) in readers {
        let_out(ctx, name, account)?;
    }
    Ok(left)
}

pub(crate) fn offered(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<SecretRef>, Error> {
    Ok(READS
        .range_of(ctx, &account, page)?
        .map(|(_, owner, name)| SecretRef { owner, name }))
}

pub(crate) fn shared(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageRows<RefRow>, Error> {
    let read = READS.range_of(ctx, &account, page)?;
    let mut items = Vec::new();
    for (_, owner, name) in read.items {
        let secret = SECRETS.get(ctx, &(owner, name.clone()))?;
        items.extend(secret.map(|secret| RefRow {
            owner,
            name,
            secret,
        }));
    }
    let next = read.next;
    Ok(PageRows { items, next })
}

pub(crate) fn offered_to(
    ctx: &QueryCtx,
    name: &Name,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    Ok(READERS
        .range_of(ctx, name, page)?
        .map(|(_, _, account)| account))
}
