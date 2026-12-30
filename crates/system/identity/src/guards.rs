//! Guards: the keys of an account that sign only once its person was checked, as that person says, since
//! nothing here shows how a key is kept. While an account has one, what counts wants a guard's
//! signature: here (`wanted`) as in every program that has such ops (`identity_contract::by_guard`).
use ::program::{Error, ExecCtx, QueryCtx, not_found};
use store::{PageRequest, PageResponse, Set};

use crate::refusals::how_to_ask;
use crate::rules::{account, acting};
use crate::{Account, AccountNumber, Key, Op, counts, unguarded};

pub(crate) const GUARDS: Set<(AccountNumber, Vec<u8>)> = Set::new("guard/");

const NAMED_IN_A_REFUSAL: u64 = 3;

fn stand_on(ctx: &QueryCtx, number: AccountNumber) -> Result<bool, Error> {
    let first = GUARDS.range_of(ctx, &number, &PageRequest::first(1))?;
    Ok(!first.items.is_empty())
}

pub(crate) fn is_one(ctx: &QueryCtx, number: AccountNumber, key: &[u8]) -> bool {
    GUARDS.has(ctx, &(number, key.to_vec()))
}

/// Whether what counts goes through for an account signed by this key of it.
pub(crate) fn may_count(ctx: &QueryCtx, number: AccountNumber, key: &[u8]) -> Result<bool, Error> {
    Ok(is_one(ctx, number, key) || !stand_on(ctx, number)?)
}

pub(crate) fn of(
    ctx: &QueryCtx,
    number: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Key>, Error> {
    let guards = GUARDS.range_of(ctx, &number, page)?;
    let held = match guards.items.is_empty() {
        true => Vec::new(),
        false => account(ctx, number)?.keys().to_vec(),
    };
    guards.try_map(|(_, guard)| {
        let key = held.iter().find(|key| key.key == guard).cloned();
        key.ok_or_else(|| not_found("a guard is a key of its account"))
    })
}

/// Refuses an op of identity's that counts and that no guard of the sender's signed. A key that joins
/// signs its own frame, so what lets it in is judged there (`signs`, by `rules::add_key`), and which
/// key takes which off as it goes (`rules::remove_key`).
pub(crate) fn wanted(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let judged_by_whose_keys = matches!(op, Op::RemoveKey { .. });
    match counts(op) && !judged_by_whose_keys {
        true => by_one(ctx),
        false => Ok(()),
    }
}

/// Refuses a frame that another key than a guard signed, where the sender has one.
pub(crate) fn by_one(ctx: &ExecCtx) -> Result<(), Error> {
    match ctx.env().signer() {
        Ok(key) => signs(ctx, acting(ctx)?, &key),
        Err(_) => Ok(()),
    }
}

/// Refuses where `key`, one of the account's, says yes to something that counts and is no guard.
pub(crate) fn signs(ctx: &QueryCtx, number: AccountNumber, key: &[u8]) -> Result<(), Error> {
    if may_count(ctx, number, key)? {
        return Ok(());
    }
    let named = of(ctx, number, &PageRequest::first(NAMED_IN_A_REFUSAL))?;
    let labels = named.items.into_iter().map(|guard| guard.label);
    Err(unguarded(labels, &how_to_ask(ctx, number)?))
}

pub(crate) fn set(ctx: &ExecCtx, keys: Vec<Vec<u8>>, guards: bool) -> Result<(), Error> {
    let number = crate::entrusted::a_person_signs(ctx)?;
    all_on(&account(ctx, number)?, &keys)?;
    mark(ctx, number, keys, guards);
    Ok(())
}

pub(crate) fn all_on(account: &Account, keys: &[Vec<u8>]) -> Result<(), Error> {
    match keys.iter().find(|key| !account.holds(key)) {
        None => Ok(()),
        Some(key) => Err(not_found(format!(
            "the key {} is not on your account: Get lists the keys it has, and AddGuard puts a new one on",
            abi::hex(key)
        ))),
    }
}

pub(crate) fn mark(ctx: &ExecCtx, number: AccountNumber, keys: Vec<Vec<u8>>, guards: bool) {
    for key in keys {
        let at = (number, key);
        match guards {
            true => GUARDS.insert(ctx, &at),
            false => GUARDS.remove(ctx, &at),
        }
    }
}
