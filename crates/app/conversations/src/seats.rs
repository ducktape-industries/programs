//! Which sealed conversations each account sits in as its one account leaf, and the MLS key each
//! leaf stands on: kept as a commit changes a group's leaves, so a device that moves its account's
//! leaves to a new key asks for the ones left, and the key kept before identity goes with its last.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Range, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use mls_groups::{Asked, GROUPS, Group, Registry};
use store::{Item, Map, Set};

use crate::legacy::{ACCOUNT_KEYS, ACCOUNT_UPLOADS};
use crate::state::RootKey;
use crate::{AccountNumber, AccountSeat, Resource};

type Seat = (ProgramId, AccountNumber, [u8; 32]);

pub const SEATS: Set<(ProgramId, AccountNumber, [u8; 32], RootKey)> = Set::new("account-seat/");
pub const INDEXING: Item<Indexing> = Item::new("account-seats-indexing");
pub const DOORS: Map<RootKey, (u64, Vec<u8>)> = Map::new("mls-door/");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, PartialEq, Eq)]
pub enum Indexing {
    Groups(Option<RootKey>),
    Keys(Option<(ProgramId, AccountNumber)>),
    Done,
}

fn seats(group: &Group) -> BTreeSet<Seat> {
    (group.leaves.iter().flatten())
        .filter_map(|leaf| {
            let (program, account) = mls_groups::account_of(&leaf.device)?;
            Some((program, account, leaf.mls_signature_key))
        })
        .collect()
}

pub(crate) fn sit(ctx: &ExecCtx, root_key: &str, group: &Group) {
    for (program, account, key) in seats(group) {
        SEATS.insert(ctx, &(program, account, key, root_key.to_owned()));
    }
}

pub(crate) fn of(ctx: &QueryCtx, root_key: &str) -> Result<BTreeSet<Seat>, Error> {
    let group = GROUPS.get(ctx, &root_key.to_owned())?;
    Ok(group.as_ref().map(seats).unwrap_or_default())
}

pub(crate) fn committed(
    ctx: &ExecCtx,
    root_key: &str,
    before: &BTreeSet<Seat>,
) -> Result<(), Error> {
    let after = of(ctx, root_key)?;
    for (program, account, key) in after.difference(before).cloned() {
        SEATS.insert(ctx, &(program, account, key, root_key.to_owned()));
    }
    for (program, account, key) in before.difference(&after).cloned() {
        SEATS.remove(ctx, &(program, account, key, root_key.to_owned()));
    }
    if INDEXING.get(ctx)? != Some(Indexing::Done) {
        return Ok(());
    }
    let moved: BTreeSet<(ProgramId, AccountNumber)> = (before.symmetric_difference(&after))
        .map(|(program, account, _)| (program.clone(), *account))
        .collect();
    for (program, account) in moved {
        let_go(ctx, &program, account)?;
    }
    Ok(())
}

fn current_key(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
) -> Result<Option<[u8; 32]>, Error> {
    let leaf = Asked::account_leaves(ctx, program, &[account], &[])?.pop();
    Ok(leaf.flatten().and_then(|leaf| leaf.mls_signature_key))
}

fn let_go(ctx: &ExecCtx, program: &ProgramId, account: AccountNumber) -> Result<(), Error> {
    let at = (program.clone(), account);
    let Some(kept) = ACCOUNT_KEYS.get(ctx, &at)? else {
        return Ok(());
    };
    let Some(current) = current_key(ctx, program, account)? else {
        return Ok(());
    };
    let under_it = SEATS.prefix_of(&(program.clone(), account, kept.mls_signature_key));
    let seated = !SEATS.scan(ctx, under_it.limit(1))?.is_empty();
    let needed = seated && current != kept.mls_signature_key;
    if needed {
        return Ok(());
    }
    ACCOUNT_KEYS.remove(ctx, &at);
    for (upload, _) in ACCOUNT_UPLOADS.scan(ctx, ACCOUNT_UPLOADS.prefix_of(&at))? {
        ACCOUNT_UPLOADS.remove(ctx, &upload);
    }
    Ok(())
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    match index_page(ctx, limit)? {
        true => crate::retired::next_block(ctx, &crate::Op::IndexSeats { limit }),
        false => Ok(()),
    }
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("indexing the seats needs a nonzero page limit"));
    }
    let next = match INDEXING.get(ctx)?.unwrap_or(Indexing::Groups(None)) {
        Indexing::Groups(after) => index_groups(ctx, after, limit)?,
        Indexing::Keys(after) => let_go_unneeded(ctx, after, limit)?,
        Indexing::Done => return Ok(false),
    };
    INDEXING.put(ctx, &next);
    Ok(next != Indexing::Done)
}

fn index_groups(ctx: &ExecCtx, after: Option<RootKey>, limit: u64) -> Result<Indexing, Error> {
    let mut range = GROUPS.prefix_of(&());
    if let Some(after) = after {
        range = range.after(GROUPS.key(&after));
    }
    let page = GROUPS.scan(ctx, range.limit(limit))?;
    for (root_key, group) in &page {
        sit(ctx, root_key, group);
        DOORS.remove(ctx, root_key);
    }
    let whole = page.len() as u64 == limit;
    Ok(match page.into_iter().next_back() {
        Some((last, _)) if whole => Indexing::Groups(Some(last)),
        _ => Indexing::Keys(None),
    })
}

fn let_go_unneeded(
    ctx: &ExecCtx,
    after: Option<(ProgramId, AccountNumber)>,
    limit: u64,
) -> Result<Indexing, Error> {
    let mut range = ACCOUNT_KEYS.prefix_of(&());
    if let Some(after) = after {
        range = range.after(ACCOUNT_KEYS.key(&after));
    }
    let page = ACCOUNT_KEYS.scan(ctx, range.limit(limit))?;
    for ((program, account), _) in &page {
        let_go(ctx, program, *account)?;
    }
    let whole = page.len() as u64 == limit;
    Ok(match page.into_iter().next_back() {
        Some((last, _)) if whole => Indexing::Keys(Some(last)),
        _ => Indexing::Done,
    })
}

pub(crate) fn old(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    after: Option<AccountSeat>,
    limit: u32,
) -> Result<(Vec<AccountSeat>, Option<AccountSeat>), Error> {
    let limit = limit.max(1) as usize;
    let every = SEATS.prefix_of(&(program.clone(), account));
    let ranges = match current_key(ctx, program, account)? {
        None => vec![every],
        Some(key) => {
            let current = SEATS.prefix_of(&(program.clone(), account, key));
            let below = Range::new(every.start, Some(current.start));
            let above = current.end.map(|end| Range::new(end, every.end));
            std::iter::once(below).chain(above).collect()
        }
    };
    let past = after.map(|seat| {
        let at = (
            program.clone(),
            account,
            seat.mls_signature_key,
            seat.resource.key(),
        );
        every_after(&SEATS.key(&at))
    });
    let mut found = Vec::new();
    for range in ranges {
        let start = past
            .clone()
            .map_or(range.start.clone(), |past| past.max(range.start));
        let empty = range.end.as_ref().is_some_and(|end| *end <= start);
        let left = limit + 1 - found.len();
        if empty || left == 0 {
            continue;
        }
        let page = Range::new(start, range.end).limit(left as u64);
        found.extend(SEATS.scan(ctx, page)?);
    }
    let more = found.len() > limit;
    found.truncate(limit);
    let seats: Vec<AccountSeat> = (found.into_iter())
        .filter_map(|(_, _, mls_signature_key, root_key)| {
            Some(AccountSeat {
                resource: Resource::of_key(&root_key)?,
                mls_signature_key,
            })
        })
        .collect();
    let next = seats.last().cloned().filter(|_| more);
    Ok((seats, next))
}

fn every_after(key: &[u8]) -> Vec<u8> {
    [key, &[0]].concat()
}
