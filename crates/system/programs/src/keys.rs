//! A name handed to a key that is on no account yet, as a founding hands its founder's: it is for the
//! first account the key joins, and stays that account's once the key leaves it. The next op that comes
//! while the key is there keeps which it was. A key that left before any came is nobody's, so whoever
//! finds an old one gets nothing by it.
use ::program::{AccountNumber, Ask, Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::{Query, Reply};
use identity_role::{Contract, ask};
use store::Map;

use crate::Holder;
use crate::rules::{NAMESPACES, OWNERS};

/// The account each key was found on.
pub(crate) const SETTLED: Map<Vec<u8>, AccountNumber> = Map::new("key-is/");
/// How often each key that waits for one had joined an account as a name was handed to it.
pub(crate) const UNSETTLED: Map<Vec<u8>, u64> = Map::new("key-waits/");

pub(crate) fn settled(ctx: &QueryCtx, holder: Holder) -> Result<Holder, Error> {
    let Holder::Key(key) = holder else {
        return Ok(holder);
    };
    let account = match (SETTLED.get(ctx, &key)?, UNSETTLED.get(ctx, &key)?) {
        (Some(account), _) => Some(account),
        (None, Some(joined)) => joined_since(ctx, &key, joined)?,
        (None, None) => None,
    };
    Ok(account.map_or(Holder::Key(key), Holder::Account))
}

/// Whom a name handed to `holder` now goes to: the account its key is on, where it is on one.
pub(crate) fn whom_it_is(ctx: &QueryCtx, holder: Holder) -> Result<Holder, Error> {
    let Holder::Key(key) = holder else {
        return Ok(holder);
    };
    let account = account_of(ctx, &key)?;
    Ok(account.map_or(Holder::Key(key), Holder::Account))
}

pub(crate) fn as_handed(ctx: &ExecCtx, holder: Holder) -> Result<Holder, Error> {
    match whom_it_is(ctx, holder)? {
        Holder::Key(key) => {
            if !SETTLED.has(ctx, &key) {
                UNSETTLED.put(ctx, &key, &joined(ctx, &key)?);
            }
            Ok(Holder::Key(key))
        }
        handed => Ok(handed),
    }
}

/// What identity can't answer now is asked again with the next op: no change waits on it, the one that
/// mends identity least of all.
pub(crate) fn settle(ctx: &ExecCtx) -> Result<(), Error> {
    for (key, joined) in UNSETTLED.all(ctx)? {
        if let Ok(Some(account)) = joined_since(ctx, &key, joined) {
            SETTLED.put(ctx, &key, &account);
            UNSETTLED.remove(ctx, &key);
        }
    }
    Ok(())
}

/// Builds before these tables asked identity which account a key was first on, with every read.
pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    let owners = OWNERS.all(ctx)?.into_iter().map(|(_, holder)| holder);
    let namespaces = NAMESPACES.all(ctx)?.into_iter().map(|(_, holder)| holder);
    for holder in owners.chain(namespaces) {
        let Holder::Key(key) = holder else {
            continue;
        };
        let is_kept = SETTLED.has(ctx, &key) || UNSETTLED.has(ctx, &key);
        if is_kept {
            continue;
        }
        match first_account_of(ctx, &key)? {
            Some(first) => SETTLED.put(ctx, &key, &first),
            None => UNSETTLED.put(ctx, &key, &0),
        }
    }
    Ok(())
}

fn joined_since(ctx: &QueryCtx, key: &[u8], before: u64) -> Result<Option<AccountNumber>, Error> {
    match joined(ctx, key)? == before + 1 {
        true => account_of(ctx, key),
        false => Ok(None),
    }
}

fn joined(ctx: &QueryCtx, key: &[u8]) -> Result<u64, Error> {
    let key = key.to_vec();
    Ok(where_filled(ctx, ask::Generation { key })?.unwrap_or_default())
}

fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let key = key.to_vec();
    Ok(where_filled(ctx, ask::OfKey { key })?.flatten())
}

/// Nothing where nobody fills the identity role.
fn where_filled<A: Ask<Program = Contract>>(
    ctx: &QueryCtx,
    ask: A,
) -> Result<Option<A::Reply>, Error> {
    let is_filled = ctx.env().roles.get(abi::role::IDENTITY).is_some();
    is_filled.then(|| ctx.ask_role(ask)).transpose()
}

fn first_account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    let Some(identity) = env.roles.get(abi::role::IDENTITY) else {
        return Ok(None);
    };
    let key = key.to_vec();
    match ctx.query::<Query, Reply>(identity, &Query::FirstAccountOf { key })? {
        Reply::Number(first) => Ok(first),
        other => Err(unexpected_reply(identity, "FirstAccountOf", &other)),
    }
}
