//! What encryption answers: how a thing's key stands, for anybody; its openers, its versions and the keys
//! that were brought, for those who open it and its own program; and what an account's own devices read.
use ::program::{AccountNumber, Error, QueryCtx, unauthorized};
use identity_contract::{Reading, ReadingAccount};
use store::PageRows;

use crate::currency::{Fit, fit, newest, state, states};
use crate::openers::{is_an_opener, resource, thing};
use crate::state::{
    At, BACKS, BROUGHT, COPIES, NAMES, OPENERS, OPENS, OWED, SEALED, THINGS, Thing, VERSIONS,
};
use crate::{
    Brought, Held, Key, KeyCopy, Opener, Owed, PageRequest, Resource, Version, Work, accounts,
};

const OPENERS_A_PAGE: u64 = 100;
const THINGS_A_PAGE: u64 = 50;
const VERSIONS_A_PAGE: u64 = 20;
const BACKS_SHOWN: u64 = 20;

pub(crate) fn key(ctx: &QueryCtx, named: &Resource) -> Result<Option<Key>, Error> {
    let thing = thing(ctx, named)?;
    let Some(row) = THINGS.get(ctx, &thing)? else {
        return Ok(None);
    };
    let is_current = fit(ctx, &thing, &row)? == Fit::Stands;
    let made = newest(ctx, &thing)?;
    Ok(Some(Key {
        version: row.newest.unwrap_or(0),
        is_current,
        bound_to: thing.0,
        public: made.map(|(_, made)| made.public),
    }))
}

fn asking(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    Ok(match ctx.reading()? {
        Reading::Chain => None,
        Reading::Account(account) => account,
        Reading::Ephemeral(_) => None,
    })
}

fn is_its_program(ctx: &QueryCtx, thing: &Thing) -> Result<bool, Error> {
    let (Ok(asking), None) = (ctx.env().sending_program(), ctx.reads_for()) else {
        return Ok(false);
    };
    Ok(NAMES.stored(ctx, &asking)? == thing.0)
}

fn opener(ctx: &QueryCtx, thing: &Thing) -> Result<Option<AccountNumber>, Error> {
    if is_its_program(ctx, thing)? {
        return Ok(None);
    }
    match ctx.reading()? {
        Reading::Chain => Ok(None),
        Reading::Account(Some(account)) => {
            is_an_opener(ctx, thing, account)?;
            Ok(Some(account))
        }
        Reading::Account(None) | Reading::Ephemeral(_) => Err(unauthorized(
            "only those who open a thing read this of it: ask with a key of an account that does",
        )),
    }
}

pub(crate) fn openers(
    ctx: &QueryCtx,
    named: &Resource,
    page: &PageRequest,
) -> Result<Option<PageRows<Opener>>, Error> {
    let thing = thing(ctx, named)?;
    let Some(row) = THINGS.get(ctx, &thing)? else {
        return Ok(None);
    };
    opener(ctx, &thing)?;
    let read = OPENERS.range_of(ctx, &thing, &page.bounded(OPENERS_A_PAGE))?;
    let accounts: Vec<AccountNumber> = read.items.iter().map(|(_, account)| *account).collect();
    let at = (thing, row.newest.unwrap_or(0));
    let states = states(ctx, &at, &accounts)?.into_iter();
    Ok(Some(PageRows {
        items: states
            .map(|(account, state)| Opener { account, state })
            .collect(),
        next: read.next,
    }))
}

pub(crate) fn versions(
    ctx: &QueryCtx,
    named: &Resource,
    page: &PageRequest,
) -> Result<PageRows<Version>, Error> {
    let thing = thing(ctx, named)?;
    if !THINGS.has(ctx, &thing) {
        return Ok(nothing());
    }
    let account = opener(ctx, &thing)?;
    let page = page.bounded(VERSIONS_A_PAGE);
    let listing = page.listing(ctx, PageRequest::scope_of(&("versions", &thing)))?;
    let newest = THINGS.get(ctx, &thing)?.and_then(|row| row.newest);
    let numbers = (1..=newest.unwrap_or(0)).rev();
    let numbers = numbers.map(|version| (version.to_be_bytes().to_vec(), version));
    let read = listing.reply_descending(numbers);
    let versions = read.try_map(|version| one(ctx, &(thing.clone(), version), account))?;
    Ok(versions.filter_map(|version| version).into())
}

fn one(ctx: &QueryCtx, at: &At, account: Option<AccountNumber>) -> Result<Option<Version>, Error> {
    let Some(row) = VERSIONS.get(ctx, at)? else {
        return Ok(None);
    };
    let copy = match account {
        Some(account) => copy(ctx, at, account)?,
        None => None,
    };
    let backs = BACKS.scan(ctx, BACKS.prefix_of(at).limit(BACKS_SHOWN))?;
    Ok(Some(Version {
        version: at.1,
        public: row.public,
        copy,
        backs: backs.into_iter().map(|(_, back)| back).collect(),
    }))
}

fn copy(ctx: &QueryCtx, at: &At, account: AccountNumber) -> Result<Option<KeyCopy>, Error> {
    let slot = (at.clone(), account);
    let kept = COPIES.get(ctx, &slot)?.zip(SEALED.get(ctx, &slot)?);
    Ok(kept.map(|(copy, sealed)| KeyCopy {
        account,
        under: copy.under,
        sealed,
    }))
}

pub(crate) fn brought(
    ctx: &QueryCtx,
    named: &Resource,
    page: &PageRequest,
) -> Result<PageRows<Brought>, Error> {
    let thing = thing(ctx, named)?;
    if !THINGS.has(ctx, &thing) {
        return Ok(nothing());
    }
    opener(ctx, &thing)?;
    let rows = BROUGHT.range_of(ctx, &thing, page)?;
    let brought = rows.map(|((_, name, by), sealed)| Brought { name, by, sealed });
    Ok(brought.into())
}

pub(crate) fn owed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<Owed>, Error> {
    let Some(account) = asking(ctx)? else {
        return Ok(nothing());
    };
    let rows = OWED.range_of(ctx, &account, &page.bounded(THINGS_A_PAGE))?;
    let owed = rows.try_map(|((_, thing), work)| asked(ctx, thing, work))?;
    Ok(owed.into())
}

fn asked(ctx: &QueryCtx, thing: Thing, work: Work) -> Result<Owed, Error> {
    Ok(Owed {
        thing: resource(ctx, &thing)?,
        newest: THINGS.get(ctx, &thing)?.and_then(|row| row.newest),
        bound_to: thing.0,
        work,
    })
}

pub(crate) fn things(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<Held>, Error> {
    let Some(account) = asking(ctx)? else {
        return Ok(nothing());
    };
    let read = OPENS.range_of(ctx, &account, &page.bounded(THINGS_A_PAGE))?;
    let live = accounts::live(ctx, &[account])?.remove(&account);
    let held = read.try_map(|(_, thing)| held(ctx, thing, account, live))?;
    Ok(held.filter_map(|held| held).into())
}

fn held(
    ctx: &QueryCtx,
    thing: Thing,
    account: AccountNumber,
    live: Option<u32>,
) -> Result<Option<Held>, Error> {
    let Some((version, made)) = newest(ctx, &thing)? else {
        return Ok(None);
    };
    let at = (thing, version);
    let kept = COPIES.get(ctx, &(at.clone(), account))?;
    Ok(Some(Held {
        thing: resource(ctx, &at.0)?,
        version,
        public: made.public,
        state: state(kept.as_ref(), live),
        copy: copy(ctx, &at, account)?,
        bound_to: at.0.0,
    }))
}

fn nothing<T>() -> PageRows<T> {
    PageRows {
        items: Vec::new(),
        next: None,
    }
}
