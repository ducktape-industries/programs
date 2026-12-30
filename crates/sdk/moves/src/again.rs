//! The walks that begin again when a network that went back to older code takes this code again: which
//! walks and tables that older code knew, as the code itself declares them, tell which of its rows no
//! walk has met.
use std::collections::BTreeSet;

use borsh::schema::BorshSchemaContainer;
use program::schema::{self, SECTION};
use program::{BlobId, Error, ExecCtx, QueryCtx};
use store::{Item, Map, MoveReached, REACHED, Set};

use crate::Move;
use crate::changes::landed_since;

pub(crate) const AGAIN: Set<String> = Set::new("moves_again/");
/// The last row a walk that begins again has cleared of the tables it clears first.
pub(crate) const CLEARED_TO: Map<String, Vec<u8>> = Map::new("moves_cleared/");
/// The time of the newest landing asked about.
pub(crate) const CONSIDERED: Item<u64> = Item::new("moves_considered");

const CLEARED: u64 = 200;

/// What code says of itself in its interface: the tables it keeps and, since builds say so, the
/// walks its upgrades make. None where it says nothing or is held no more.
struct Kept {
    tables: Option<BTreeSet<String>>,
    walks: Option<Vec<String>>,
}

impl Kept {
    fn by(ctx: &QueryCtx, code: BlobId) -> Kept {
        let section = program::section::read(ctx, code, SECTION).ok().flatten();
        let schema = section.and_then(|bytes| borsh::from_slice(&bytes).ok());
        Kept {
            tables: schema.as_ref().and_then(declared),
            walks: schema.as_ref().and_then(|schema| schema::walks(schema)),
        }
    }

    fn clears_from_a_place(&self) -> bool {
        let kept = self.tables.as_ref();
        kept.is_some_and(|kept| kept.contains(CLEARED_TO.table().name))
    }

    fn passed_over(&self, each: &Move) -> bool {
        if let Some(walks) = &self.walks {
            return !walks.iter().any(|walk| walk == each.name);
        }
        let Some(kept) = &self.tables else {
            return true;
        };
        let walked = kept.contains(REACHED.table().name);
        let says_no_table = each.into.is_empty() && each.whole.is_none() && each.out_of.is_empty();
        let mark = each.whole.as_ref().map(|whole| &whole.mark);
        let mut new_ones = each.into.iter().chain(mark);
        let every_new_one = new_ones.all(|table| kept.contains(table.name));
        let an_old_one = each.out_of.iter().any(|table| kept.contains(*table));
        !walked || says_no_table || !every_new_one || an_old_one
    }
}

fn declared(schema: &BorshSchemaContainer) -> Option<BTreeSet<String>> {
    let tables = schema::returned(schema, schema::roots(schema)?.tables?)?;
    Some(
        tables
            .into_iter()
            .map(|(name, _)| name.to_owned())
            .collect(),
    )
}

/// Takes in a program's own landing, and what landed since it last asked. The programs role lists this
/// landing only once the block's upgrades have run, at this block's time: asked about again then, it would
/// begin the walks a second time.
pub(crate) fn this_landing(ctx: &ExecCtx, moves: &[Move], ran_before: BlobId) -> Result<(), Error> {
    after_each_landing(ctx, moves)?;
    after(ctx, moves, ran_before);
    CONSIDERED.put(ctx, &ctx.env().time);
    Ok(())
}

fn after(ctx: &ExecCtx, moves: &[Move], ran_before: BlobId) {
    let kept = Kept::by(ctx, ran_before);
    if !kept.clears_from_a_place() {
        for each in moves {
            CLEARED_TO.remove(ctx, &each.name.to_owned());
        }
    }
    let begins = |each: &&Move| kept.passed_over(each) || ended_without_its_mark(ctx, each);
    from_the_start(ctx, moves.iter().filter(begins));
}

// As every walk with a mark stands on a network founded before `founded` wrote the marks: its
// readers would never trust what the walk fills.
fn ended_without_its_mark(ctx: &QueryCtx, each: &Move) -> bool {
    let Some(whole) = &each.whole else {
        return false;
    };
    let reached = REACHED.get(ctx, &each.name.to_owned());
    let ended = matches!(reached, Ok(Some(MoveReached::End)));
    ended && ctx.get(whole.mark.name).is_none()
}

pub(crate) fn from_the_start<'m>(ctx: &ExecCtx, moves: impl IntoIterator<Item = &'m Move>) {
    for each in moves {
        let name = each.name.to_owned();
        REACHED.remove(ctx, &name);
        not_whole(ctx, each);
        if !each.clears.is_empty() {
            CLEARED_TO.remove(ctx, &name);
            AGAIN.insert(ctx, &name);
        }
    }
}

pub(crate) fn not_whole(ctx: &ExecCtx, each: &Move) {
    if let Some(whole) = &each.whole {
        ctx.delete(whole.mark.name);
    }
}

pub(crate) fn after_each_landing(ctx: &ExecCtx, moves: &[Move]) -> Result<(), Error> {
    let considered = CONSIDERED.get(ctx)?;
    let landed = landed_since(ctx, considered);
    for code in landed.ran_before {
        after(ctx, moves, code);
    }
    let newer = landed.newest.filter(|newest| Some(*newest) != considered);
    if let Some(newest) = newer {
        CONSIDERED.put(ctx, &newest);
    }
    Ok(())
}

pub(crate) fn clears(ctx: &ExecCtx, each: &Move) -> Result<bool, Error> {
    let name = each.name.to_owned();
    if !AGAIN.has(ctx, &name) {
        return Ok(false);
    }
    not_whole(ctx, each);
    let tables: Vec<&str> = each.clears.iter().map(|table| table.name).collect();
    let on = crate::clear(ctx, &tables, CLEARED_TO.get(ctx, &name)?, CLEARED);
    let written_since = || crate::clear(ctx, &tables, None, CLEARED);
    match on.or_else(written_since) {
        Some(place) => {
            CLEARED_TO.put(ctx, &name, &place);
            Ok(true)
        }
        None => {
            CLEARED_TO.remove(ctx, &name);
            AGAIN.remove(ctx, &name);
            Ok(false)
        }
    }
}
