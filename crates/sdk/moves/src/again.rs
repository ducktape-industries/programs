//! The walks that begin again when a network that went back to older code takes this code again: which
//! walks and tables that older code knew, as the code itself declares them, tell which of its rows no
//! walk has met.
use std::collections::BTreeSet;

use borsh::schema::BorshSchemaContainer;
use program::schema::{self, SECTION, Table};
use program::{BlobId, Error, ExecCtx, QueryCtx, Range};
use programs_contract::{Change, Query, Reply as Programs};
use store::{Item, PageRequest, REACHED, Set};

use crate::Move;

pub(crate) const AGAIN: Set<String> = Set::new("moves_again/");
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
            walks: schema.as_ref().and_then(schema::walks),
        }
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
        let mut new_ones = each.into.iter().chain(&each.whole);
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

pub(crate) fn after(ctx: &ExecCtx, moves: &[Move], ran_before: BlobId) {
    let kept = Kept::by(ctx, ran_before);
    from_the_start(ctx, moves.iter().filter(|each| kept.passed_over(each)));
}

pub(crate) fn from_the_start<'m>(ctx: &ExecCtx, moves: impl IntoIterator<Item = &'m Move>) {
    for each in moves {
        let name = each.name.to_owned();
        REACHED.remove(ctx, &name);
        not_whole(ctx, each);
        if !each.clears.is_empty() {
            AGAIN.insert(ctx, &name);
        }
    }
}

fn not_whole(ctx: &ExecCtx, each: &Move) {
    if let Some(whole) = each.whole {
        ctx.delete(whole.name);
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

/// The time of the newest landing of any program, and the code each landing of this one replaced.
#[derive(Default)]
struct Since {
    newest: Option<u64>,
    ran_before: Vec<BlobId>,
}

// A program that never asked before takes its own newest landing alone.
fn landed_since(ctx: &ExecCtx, considered: Option<u64>) -> Since {
    let mut since = Since::default();
    let env = ctx.env();
    let Some(programs) = env.roles.get(abi::role::PROGRAMS) else {
        return since;
    };
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let answer = ctx.query(programs.clone(), &Query::Landed { page });
        let Ok(Programs::Landed(landed)) = answer else {
            return since;
        };
        for landed in landed.items {
            let was_considered = considered.is_some_and(|time| landed.time <= time);
            if was_considered {
                return since;
            }
            since.newest = since.newest.max(Some(landed.time));
            if !brings(&landed.change, &env.program) {
                continue;
            }
            since.ran_before.extend(landed.before);
            if considered.is_none() {
                return since;
            }
        }
        match landed.next {
            Some(next) => after = Some(next),
            None => return since,
        }
    }
}

fn brings(change: &Change, program: &str) -> bool {
    match change {
        Change::Set(entry) | Change::Publish { entry, .. } => entry.program == program,
        _ => false,
    }
}

pub(crate) fn clears(ctx: &ExecCtx, each: &Move) -> bool {
    let name = each.name.to_owned();
    if !AGAIN.has(ctx, &name) {
        return false;
    }
    not_whole(ctx, each);
    let mut left = CLEARED;
    for table in each.clears {
        let rows = ctx.scan(rows_of(table).limit(left));
        left -= rows.len() as u64;
        for row in rows {
            ctx.delete(row.key);
        }
        if left == 0 {
            return true;
        }
    }
    AGAIN.remove(ctx, &name);
    false
}

fn rows_of(table: &Table) -> Range {
    let one_row = !table.name.ends_with('/');
    match one_row {
        true => Range::new(table.name, Some([table.name.as_bytes(), &[0]].concat())),
        false => Range::prefix(table.name),
    }
}
