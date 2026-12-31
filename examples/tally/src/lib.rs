//! tally: the things people here keep count of, each with a name, a note and a count. Its view,
//! tally-view, reads and writes them through tally-contract.
#[cfg(test)]
mod tests;

use program::schema::{Calls, Table};
use program::tools::Tools;
use program::{AccountNumber, Error, ExecCtx, Program, QueryCtx, invalid, not_found};
use store::{Item, Map};
pub use tally_contract::*;

const THINGS: Map<u64, Thing> = Map::new("thing/");
/// The id given last, so that none is given twice.
const LAST: Item<u64> = Item::new("last");

pub struct Tally;

impl Program for Tally {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const TABLES: &'static [Table] = &[THINGS.table(), LAST.table()];
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    fn calls() -> Option<Calls> {
        program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let account = ctx.sender_account()?;
        match op {
            Op::Add { name, note } => add(ctx, account, &name, &note),
            Op::Count { id, by } => count(ctx, id, by),
            Op::Change { id, name, note } => change(ctx, id, &name, &note),
            Op::Remove { id } => remove(ctx, id),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Things { page } => {
                Reply::Things(THINGS.range(ctx, &page)?.map(|(_, thing)| thing))
            }
            Query::Thing { id } => Reply::Thing(THINGS.get(ctx, &id)?),
        })
    }
}

fn add(ctx: &ExecCtx, by: AccountNumber, name: &str, note: &str) -> Result<(), Error> {
    let (name, note) = written(name, note)?;
    let id = LAST.update(ctx, |last| *last += 1)?;
    let thing = Thing {
        id,
        name,
        note,
        count: 0,
        by,
    };
    THINGS.put(ctx, &id, &thing);
    ctx.set_return_data(program::abi::encode(&id));
    Ok(())
}

fn count(ctx: &ExecCtx, id: u64, by: u64) -> Result<(), Error> {
    let mut thing = held(ctx, id)?;
    thing.count = thing.count.checked_add(by).ok_or_else(|| {
        invalid(format!(
            "{} and {by} more is over what can be counted",
            thing.count
        ))
    })?;
    THINGS.put(ctx, &id, &thing);
    ctx.set_return_data(program::abi::encode(&thing.count));
    Ok(())
}

fn change(ctx: &ExecCtx, id: u64, name: &str, note: &str) -> Result<(), Error> {
    let mut thing = held(ctx, id)?;
    (thing.name, thing.note) = written(name, note)?;
    THINGS.put(ctx, &id, &thing);
    Ok(())
}

fn remove(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    held(ctx, id)?;
    THINGS.remove(ctx, &id);
    Ok(())
}

fn held(ctx: &QueryCtx, id: u64) -> Result<Thing, Error> {
    let gone = || {
        not_found(format!(
            "there is no thing {id}: `things` lists those there are"
        ))
    };
    THINGS.get(ctx, &id)?.ok_or_else(gone)
}

/// A name and a note as they are kept.
fn written(name: &str, note: &str) -> Result<(String, String), Error> {
    let (name, note) = (name.trim(), note.trim());
    if name.is_empty() {
        return Err(invalid("a thing needs a name"));
    }
    for (what, text, most) in [("name", name, NAME_AT_MOST), ("note", note, NOTE_AT_MOST)] {
        let long = text.chars().count();
        if long > most {
            return Err(invalid(format!(
                "a {what} has at most {most} characters, and this one has {long}"
            )));
        }
    }
    Ok((name.to_owned(), note.to_owned()))
}
