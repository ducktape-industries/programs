//! How feeds is announced: at a feed's address, that entries came and that nobody follows it any more, and
//! at an entry's and at a thing's outside, that it stands otherwise than before and that nothing more is
//! heard of it.
//! Each goes out in a run of its own, so what whoever hears of it spends never undoes what was read.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, announcement};

use crate::state::FeedRow;
use crate::{CAME, ENDED, MOVED};

const TITLES_TOLD: usize = 5;

pub(crate) fn address(ctx: &QueryCtx, row: &FeedRow) -> Option<String> {
    at(ctx, &row.name)
}

/// The address of what has this name, a feed or a thing outside.
pub(crate) fn at(ctx: &QueryCtx, name: &str) -> Option<String> {
    let steps: Vec<&str> = name.split('/').collect();
    ducklink::path(&ctx.env().program, &steps)
}

fn entry_address(ctx: &QueryCtx, name: &str, n: u64) -> Option<String> {
    let n = n.to_string();
    let steps = name.split('/').chain([n.as_str()]);
    ducklink::path(&ctx.env().program, &steps.collect::<Vec<_>>())
}

fn announce(ctx: &ExecCtx, row: &FeedRow, said: Announced) {
    let addresses = address(ctx, row).into_iter().collect();
    announce_at(ctx, addresses, said);
}

fn announce_at(ctx: &ExecCtx, addresses: Vec<String>, said: Announced) {
    let said = Announced { addresses, ..said };
    if let Some((subscriptions, announce)) = announcement(ctx, said) {
        run_apart(ctx, subscriptions, announce);
    }
}

fn of(kind: &str, by: Option<AccountNumber>, text: String) -> Announced {
    Announced {
        addresses: Vec::new(),
        kind: kind.to_owned(),
        by,
        text,
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    }
}

/// The newest few of what is told at once, given the oldest first.
fn a_few<'a>(all: impl DoubleEndedIterator<Item = &'a str> + ExactSizeIterator) -> String {
    let has_more = all.len() > TITLES_TOLD;
    let few = all.rev().take(TITLES_TOLD);
    let few: Vec<&str> = few.chain(has_more.then_some("…")).collect();
    few.join("; ")
}

/// Tells what came by its titles, and answers the words it was told in.
pub(crate) fn came(ctx: &ExecCtx, row: &FeedRow, titles: &[String]) -> String {
    let few = a_few(titles.iter().map(String::as_str));
    let text = match titles {
        [_] => format!("New at {}: {few}", row.name),
        _ => format!("{} new at {}: {few}", titles.len(), row.name),
    };
    announce(ctx, row, of(CAME, None, text.clone()));
    text
}

/// An entry that stands otherwise than before, and how.
pub(crate) struct Moved {
    pub n: u64,
    pub said: String,
    /// Whether it is over with this, and so is what waits there.
    pub ends: bool,
}

fn moved_words(row: &FeedRow, moved: &[Moved]) -> String {
    let few = a_few(moved.iter().map(|one| one.said.as_str()));
    match moved {
        [_] => format!("Moved at {}: {few}", row.name),
        _ => format!("{} moved at {}: {few}", moved.len(), row.name),
    }
}

/// Tells of each entry that moved at its own address, which is heard at the feed's too. Where a whole page
/// did, as when a calendar is written anew, only those that somebody hears at their own address are told in
/// words of their own. The rest are told at once, those that are over with it apart.
pub(crate) fn moved(ctx: &ExecCtx, row: &FeedRow, moved: Vec<Moved>) -> Result<String, Error> {
    let words = moved_words(row, &moved);
    let (over, goes_on): (Vec<Moved>, Vec<Moved>) = moved.into_iter().partition(|one| one.ends);
    for alike in [goes_on, over] {
        let is_many = alike.len() > TITLES_TOLD;
        let mut at_once = Vec::new();
        for one in alike {
            if is_many && !is_heard(ctx, row, one.n)? {
                at_once.push(one);
            } else {
                tell_moved(ctx, row, &[one]);
            }
        }
        if !at_once.is_empty() {
            tell_moved(ctx, row, &at_once);
        }
    }
    Ok(words)
}

fn is_heard(ctx: &QueryCtx, row: &FeedRow, n: u64) -> Result<bool, Error> {
    match entry_address(ctx, &row.name, n) {
        Some(address) => subscriptions_trait::is_heard(ctx, address, None),
        None => Ok(false),
    }
}

fn tell_moved(ctx: &ExecCtx, row: &FeedRow, told: &[Moved]) {
    let ends = told.iter().all(|one| one.ends);
    let addresses = { told.iter() }.filter_map(|one| entry_address(ctx, &row.name, one.n));
    let said = Announced {
        settles: ends,
        closed: ends,
        ..of(MOVED, None, moved_words(row, told))
    };
    announce_at(ctx, addresses.collect(), said);
}

/// Tells whoever waits at an entry that was still open, if anybody does, that its feed is no longer read
/// from where it came.
pub(crate) fn heard_no_more(ctx: &ExecCtx, name: &str, n: u64) -> Result<(), Error> {
    let why = format!("Nothing more is heard of entry {n} of {name}");
    ends_what_waits(ctx, entry_address(ctx, name, n), why)
}

fn ends_what_waits(ctx: &ExecCtx, address: Option<String>, why: String) -> Result<(), Error> {
    let Some(address) = address else {
        return Ok(());
    };
    if subscriptions_trait::is_heard(ctx, address.clone(), None)? {
        let said = Announced {
            closed: true,
            ..of(ENDED, None, why)
        };
        announce_at(ctx, vec![address], said);
    }
    Ok(())
}

pub(crate) fn ended(ctx: &ExecCtx, row: &FeedRow, by: AccountNumber) {
    let text = format!("{} is followed no more", row.name);
    let said = Announced {
        closed: true,
        ..of(ENDED, Some(by), text)
    };
    announce(ctx, row, said);
}

/// How a thing outside stands now.
pub(crate) struct Otherwise {
    pub said: String,
    pub is_over: bool,
}

/// `by` is whoever said so, and nobody where it was read at the thing's service.
pub(crate) fn stands_otherwise(
    ctx: &ExecCtx,
    path: &str,
    by: Option<AccountNumber>,
    otherwise: Otherwise,
) {
    let Otherwise { said, is_over } = otherwise;
    let said = Announced {
        settles: is_over,
        closed: is_over,
        ..of(MOVED, by, said)
    };
    announce_at(ctx, at(ctx, path).into_iter().collect(), said);
}

/// Tells whoever waits at a thing outside, if anybody does, why nothing will come of it.
pub(crate) fn gone(ctx: &ExecCtx, path: &str, why: String) -> Result<(), Error> {
    ends_what_waits(ctx, at(ctx, path), why)
}
