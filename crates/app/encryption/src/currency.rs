//! Whether what is kept now may go under a version, and how each account stands to it: worked out as it
//! is asked, from the openers, the copies and what is said of the accounts' own keys, so that nothing
//! kept here can fall behind them.
use ::program::{AccountNumber, Error, QueryCtx};
use mls_contract::{MOST_ASKED, Stand};

use crate::state::{At, COPIES, CopyRow, OPENERS, THINGS, Thing, ThingRow, VERSIONS, VersionRow};
use crate::{CopyState, accounts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fit {
    Stands,
    /// Each copy under a key its account has now was said not to open.
    Shut,
    /// There is none, or one who could have it opens the thing no more, or nobody can open it.
    Behind,
}

pub(crate) fn newest(ctx: &QueryCtx, thing: &Thing) -> Result<Option<(u32, VersionRow)>, Error> {
    let newest = THINGS.get(ctx, thing)?.and_then(|row| row.newest);
    let Some(version) = newest else {
        return Ok(None);
    };
    let row = VERSIONS.get(ctx, &(thing.clone(), version))?;
    Ok(row.map(|row| (version, row)))
}

pub(crate) fn fit(ctx: &QueryCtx, thing: &Thing, row: &ThingRow) -> Result<Fit, Error> {
    let Some(newest) = row.newest.filter(|_| row.newest > row.over) else {
        return Ok(Fit::Behind);
    };
    let at = (thing.clone(), newest);
    let mut range = COPIES.prefix_of(&at);
    let mut fit = Fit::Behind;
    loop {
        let copies = COPIES.scan(ctx, range.clone().limit(MOST_ASKED as u64))?;
        let is_a_strangers =
            |(_, account): &(At, AccountNumber)| !OPENERS.has(ctx, &(thing.clone(), *account));
        if copies.iter().any(|(slot, _)| is_a_strangers(slot)) {
            return Ok(Fit::Behind);
        }
        let under = |((_, account), copy): &((At, AccountNumber), CopyRow)| (*account, copy.under);
        let stand = accounts::stand(ctx, copies.iter().map(under).collect())?;
        for ((_, copy), stand) in copies.iter().zip(stand) {
            match (stand, copy.is_failed) {
                (Stand::Left, _) => return Ok(Fit::Behind),
                (Stand::Live, false) => fit = Fit::Stands,
                (Stand::Live, true) if fit == Fit::Behind => fit = Fit::Shut,
                (Stand::Live, true) | (Stand::Replaced, _) => {}
            }
        }
        let is_full = copies.len() == MOST_ASKED;
        match copies.last().filter(|_| is_full) {
            Some((last, _)) => range = range.after(COPIES.key(last)),
            None => return Ok(fit),
        }
    }
}

pub(crate) fn state(copy: Option<&CopyRow>, live: Option<u32>) -> CopyState {
    let Some(live) = live else {
        return CopyState::NoKey;
    };
    match copy {
        None => CopyState::NoCopy,
        Some(copy) if copy.under != live => CopyState::UnderEarlierKey,
        Some(copy) if copy.is_failed => CopyState::Failed,
        Some(_) => CopyState::Opens,
    }
}

pub(crate) fn states(
    ctx: &QueryCtx,
    at: &At,
    accounts: &[AccountNumber],
) -> Result<Vec<(AccountNumber, CopyState)>, Error> {
    let live = accounts::live(ctx, accounts)?;
    let of = |account: &AccountNumber| {
        let copy = COPIES.get(ctx, &(at.clone(), *account))?;
        let live = live.get(account).copied();
        Ok((*account, state(copy.as_ref(), live)))
    };
    accounts.iter().map(of).collect()
}
