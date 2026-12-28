//! Who may read a secret: its owner, each account the owner picked, and whoever its read policy
//! admits. An ask is judged by it as it is made, approved and answered, and a pick is the owner's yes
//! to each ask the account makes.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found};

use crate::following::{PAGE, readers_changed};
use crate::noticed;
use crate::rules::stored;
use crate::state::{Name, READERS, READS, SECRETS};
use crate::{AskRow, PageRequest, PageResponse, PageRows, RefRow, SecretRef};

fn admits(ctx: &QueryCtx, policy: u64, account: AccountNumber) -> Result<bool, Error> {
    let asked = ownership_contract::Query::Admits { policy, account };
    match ctx.query(ownership_contract::PROGRAM, &asked)? {
        ownership_contract::Reply::Admits(admitted) => Ok(admitted),
        _ => Err(invalid("ownership answered Admits with another reply")),
    }
}

pub(crate) fn is_picked(ctx: &QueryCtx, name: &Name, account: AccountNumber) -> bool {
    READERS.has(ctx, &(name.0, name.1.clone(), account))
}

pub(crate) fn asker_is_picked(ctx: &QueryCtx, ask: &AskRow) -> bool {
    let name = (ask.owner, ask.name.clone());
    ask.by.is_some_and(|account| is_picked(ctx, &name, account))
}

pub(crate) fn may_read(ctx: &QueryCtx, name: &Name, account: AccountNumber) -> Result<bool, Error> {
    let Some(secret) = SECRETS.get(ctx, name)? else {
        return Ok(false);
    };
    match secret.access.read {
        _ if is_picked(ctx, name, account) | (account == name.0) => Ok(true),
        Some(policy) => admits(ctx, policy, account),
        None => Ok(false),
    }
}

pub(crate) fn asker_may_read(ctx: &QueryCtx, ask: &AskRow) -> Result<bool, Error> {
    match ask.by {
        Some(account) => may_read(ctx, &(ask.owner, ask.name.clone()), account),
        None => Ok(false),
    }
}

pub(crate) fn still_reads(ctx: &QueryCtx, ask: &AskRow) -> Result<(), Error> {
    match asker_may_read(ctx, ask)? {
        true => Ok(()),
        false => Err(refused(ask.by)),
    }
}

pub(crate) fn refused(account: Option<AccountNumber>) -> Error {
    match account {
        Some(account) => invalid(format!(
            "account {account} may not read this secret: its maker lets an account read it with Offer"
        )),
        None => invalid(
            "a device of no account may not read this secret: sign in with an account its maker let read it",
        ),
    }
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
    let mut changed = false;
    for &account in accounts {
        if is_picked(ctx, &name, account) | (account == *owner) {
            continue;
        }
        is_an_account(ctx, account)?;
        READERS.insert(ctx, &(*owner, secret.clone(), account));
        READS.insert(ctx, &(account, *owner, secret.clone()));
        noticed::let_in(ctx, &name, account)?;
        changed = true;
    }
    followed(ctx, &name, changed)
}

fn followed(ctx: &ExecCtx, name: &Name, changed: bool) -> Result<(), Error> {
    match changed {
        true => readers_changed(ctx, name),
        false => Ok(()),
    }
}

fn let_out(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<bool, Error> {
    let (owner, secret) = name.clone();
    let reader = (owner, secret.clone(), account);
    if !READERS.has(ctx, &reader) {
        return Ok(false);
    }
    READERS.remove(ctx, &reader);
    READS.remove(ctx, &(account, owner, secret));
    noticed::let_out(ctx, name, account)?;
    Ok(true)
}

pub(crate) fn withdraw(ctx: &ExecCtx, name: Name, accounts: &[AccountNumber]) -> Result<(), Error> {
    let mut changed = false;
    for &account in accounts {
        changed |= let_out(ctx, &name, account)?;
    }
    followed(ctx, &name, changed)
}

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
