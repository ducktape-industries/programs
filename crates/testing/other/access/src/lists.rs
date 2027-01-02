//! What is kept: every list of each program's keys in one row, and who reads each program that only some
//! read.
use std::collections::BTreeMap;

use abi::{AccountNumber, ProgramId};
use access_role::{Ownership, Party};
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx};
use store::Map;

/// The lists of one program, each by the key it stands on.
pub(crate) type Lists = BTreeMap<String, Ownership>;

const LISTS: Map<ProgramId, Lists> = Map::new("lists/");

pub(crate) const READERS: Map<ProgramId, Vec<AccountNumber>> = Map::new("readers/");

pub(crate) const TABLES: &[Table] = &[LISTS.table(), READERS.table()];

pub(crate) fn of(ctx: &QueryCtx, program: &ProgramId) -> Result<Lists, Error> {
    Ok(LISTS.get(ctx, program)?.unwrap_or_default())
}

pub(crate) fn keep(ctx: &ExecCtx, program: &ProgramId, lists: &Lists) {
    LISTS.put(ctx, program, lists);
}

pub(crate) fn is_at_or_below(key: &str, top: &str) -> bool {
    let rest = key.strip_prefix(top);
    rest.is_some_and(|rest| rest.is_empty() | rest.starts_with('/'))
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    if let Some(accounts) = READERS.get(ctx, &from)? {
        READERS.remove(ctx, &from);
        READERS.put(ctx, &to, &accounts);
    }
    let now = |party: Party| match party {
        Party::Program(program) if program == from => Party::Program(to.clone()),
        party => party,
    };
    let now = |list: Ownership| match list {
        Ownership::Listed(parties) => Ownership::Listed(parties.into_iter().map(now).collect()),
        list => list,
    };
    for (program, lists) in LISTS.all(ctx)? {
        let lists = lists.into_iter().map(|(key, list)| (key, now(list)));
        let lists = lists.collect();
        if program == from {
            LISTS.remove(ctx, &from);
            keep(ctx, &to, &lists);
        } else {
            keep(ctx, &program, &lists);
        }
    }
    Ok(())
}
