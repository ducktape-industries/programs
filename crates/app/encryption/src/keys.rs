//! What the devices of those who open a thing bring for it: the next version of its key, copies of the
//! newest, the key of the version before, and the keys its texts were under before it had one here.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found, stale, wrong_state};

use crate::currency::{self, Fit, fit};
use crate::openers::{is_an_opener, thing};
use crate::owing::look;
use crate::state::{
    At, BACKS, BROUGHT, COPIES, CopyRow, GAPS, SEALED, THINGS, Thing, ThingRow, VERSIONS,
    VersionRow,
};
use crate::{
    COPIES_IN_AN_OP, COPY, KEY_BEHIND, KeyCopy, NAME, PUBLIC, Public, Resource, SCHEME, Sealed,
    UNDER_A_KEY, accounts,
};

pub(crate) struct Next {
    pub(crate) over: Option<u32>,
    pub(crate) public: Public,
    pub(crate) copies: Vec<KeyCopy>,
    pub(crate) back: Option<Vec<u8>>,
}

/// A thing that the sender opens, as it is kept.
struct Opened {
    thing: Thing,
    row: ThingRow,
    by: AccountNumber,
}

fn opened(ctx: &ExecCtx, named: &Resource) -> Result<Opened, Error> {
    let by = ctx.sender_account()?;
    let thing = thing(ctx, named)?;
    let Some(row) = THINGS.get(ctx, &thing)? else {
        return Err(not_found(format!(
            "{} made no key for {} {}: Owed lists the things that wait for this account",
            named.program, named.kind, named.id
        )));
    };
    is_an_opener(ctx, &thing, by)?;
    Ok(Opened { thing, row, by })
}

fn checked(ctx: &QueryCtx, thing: &Thing, copies: &[KeyCopy]) -> Result<(), Error> {
    if copies.len() > COPIES_IN_AN_OP {
        return Err(invalid(format!(
            "an op brings {COPIES_IN_AN_OP} copies at most: bring the rest by Copies"
        )));
    }
    let accounts: Vec<AccountNumber> = copies.iter().map(|copy| copy.account).collect();
    let named: BTreeSet<AccountNumber> = accounts.iter().copied().collect();
    if named.len() != accounts.len() {
        return Err(invalid(
            "an account has one copy, and one is named twice: leave out the second",
        ));
    }
    let live = accounts::live(ctx, &accounts)?;
    for copy in copies {
        is_an_opener(ctx, thing, copy.account)?;
        if live.get(&copy.account) != Some(&copy.under) {
            return Err(stale(format!(
                "account {}'s copy is under version {} of its key, which is not the one it has now: ask \
                 Keys of the program at the role mls and seal it again",
                copy.account, copy.under
            )));
        }
        if copy.sealed.len() != COPY {
            return Err(invalid(format!(
                "a copy has {COPY} bytes and this one {}: seal the 32 bytes of the key to the account",
                copy.sealed.len()
            )));
        }
    }
    Ok(())
}

fn keep(ctx: &ExecCtx, at: &At, copy: &KeyCopy) {
    let slot = (at.clone(), copy.account);
    let row = CopyRow {
        under: copy.under,
        is_failed: false,
    };
    COPIES.put(ctx, &slot, &row);
    SEALED.put(ctx, &slot, &copy.sealed);
}

pub(crate) fn new_key(ctx: &ExecCtx, named: &Resource, next: Next) -> Result<(), Error> {
    let Opened { thing, row, by } = opened(ctx, named)?;
    if row.newest != next.over {
        return Err(wrong_state(format!(
            "the newest version is {:?} and not {:?}, the one this comes after: another device made one \
             first, so read Owed again",
            row.newest, next.over
        )));
    }
    let is_a_public_half = (next.public.scheme == SCHEME) & (next.public.key.len() == PUBLIC);
    if !is_a_public_half {
        return Err(invalid(format!(
            "the public half of a version has {PUBLIC} bytes, of the scheme {SCHEME}: make the key by it"
        )));
    }
    checked(ctx, &thing, &next.copies)?;
    if !next.copies.iter().any(|copy| copy.account == by) {
        return Err(invalid(
            "the copies leave out their sender's own, by which it is seen that the sender has the key: \
             seal one to that account too",
        ));
    }
    let version = row.newest.map_or(1, |newest| newest + 1);
    let at = (thing.clone(), version);
    let holds_the_one_before = row.newest > row.over;
    let made = ThingRow {
        newest: Some(version),
        ..row
    };
    let made_by = VersionRow {
        public: next.public,
        by,
    };
    THINGS.put(ctx, &thing, &made);
    VERSIONS.put(ctx, &at, &made_by);
    for copy in &next.copies {
        keep(ctx, &at, copy);
    }
    match next.back {
        Some(back) => bring_back(ctx, &at, &made, by, back)?,
        None if holds_the_one_before => GAPS.insert(ctx, &at),
        None => {}
    }
    look(ctx, &thing)
}

fn bring_back(
    ctx: &ExecCtx,
    at: &At,
    row: &ThingRow,
    by: AccountNumber,
    back: Vec<u8>,
) -> Result<(), Error> {
    let first = row.over.map_or(1, |over| over + 1);
    if at.1 == first {
        return Err(invalid(format!(
            "version {first} is the first since the thing was made, and holds none before it: leave back \
             null"
        )));
    }
    if back.len() != UNDER_A_KEY {
        return Err(invalid(format!(
            "the key of the version before has {UNDER_A_KEY} bytes under this one, and this has {}: seal \
             it again",
            back.len()
        )));
    }
    BACKS.put(ctx, &(at.clone(), by), &back);
    GAPS.remove(ctx, at);
    Ok(())
}

fn key_behind(named: &Resource, version: u32) -> Error {
    let Resource { kind, id, .. } = named;
    Error::new(
        KEY_BEHIND,
        format!(
            "version {version} of the key of {kind} {id} is not current: read Owed, and make the next \
             version where that asks for it"
        ),
    )
}

pub(crate) fn copies(
    ctx: &ExecCtx,
    named: &Resource,
    version: u32,
    copies: Vec<KeyCopy>,
    back: Option<Vec<u8>>,
) -> Result<(), Error> {
    let Opened { thing, row, by } = opened(ctx, named)?;
    let at = (thing.clone(), version);
    if !VERSIONS.has(ctx, &at) {
        return Err(not_found(format!(
            "the key of {} {} has no version {version}: read Versions again",
            named.kind, named.id
        )));
    }
    if copies.is_empty() & back.is_none() {
        return Err(invalid(
            "this brings neither a copy nor back: send it with one of them",
        ));
    }
    let is_current = row.newest == Some(version) && fit(ctx, &thing, &row)? == Fit::Stands;
    if !copies.is_empty() & !is_current {
        return Err(key_behind(named, version));
    }
    checked(ctx, &thing, &copies)?;
    for copy in &copies {
        let kept = COPIES.get(ctx, &(at.clone(), copy.account))?;
        let is_there = kept.is_some_and(|kept| (kept.under == copy.under) & !kept.is_failed);
        if !is_there {
            keep(ctx, &at, copy);
        }
    }
    if let Some(back) = back {
        bring_back(ctx, &at, &row, by, back)?;
    }
    look(ctx, &thing)
}

pub(crate) fn copy_failed(ctx: &ExecCtx, named: &Resource, version: u32) -> Result<(), Error> {
    let Opened { thing, row, by } = opened(ctx, named)?;
    let slot = ((thing.clone(), version), by);
    let kept = COPIES
        .get(ctx, &slot)?
        .filter(|_| row.newest == Some(version));
    let Some(kept) = kept else {
        return Err(not_found(format!(
            "account {by} has no copy of version {version} as the newest of {} {}: read Things again",
            named.kind, named.id
        )));
    };
    if kept.is_failed {
        return Ok(());
    }
    let failed = CopyRow {
        is_failed: true,
        ..kept
    };
    COPIES.put(ctx, &slot, &failed);
    look(ctx, &thing)
}

pub(crate) fn bring(
    ctx: &ExecCtx,
    named: &Resource,
    name: String,
    sealed: Sealed,
) -> Result<(), Error> {
    let Opened { thing, row, by } = opened(ctx, named)?;
    if name.is_empty() | (name.len() > NAME) {
        return Err(invalid(format!(
            "the name of a key that is brought has 1 to {NAME} bytes, and this one {}: shorten it",
            name.len()
        )));
    }
    if sealed.bytes.len() != UNDER_A_KEY {
        return Err(invalid(format!(
            "a key that is brought has {UNDER_A_KEY} bytes under the thing's, and this has {}: seal it \
             again",
            sealed.bytes.len()
        )));
    }
    let is_current =
        row.newest == Some(sealed.version) && currency::fit(ctx, &thing, &row)? == Fit::Stands;
    if !is_current {
        return Err(key_behind(named, sealed.version));
    }
    BROUGHT.put(ctx, &(thing, name, by), &sealed);
    Ok(())
}
