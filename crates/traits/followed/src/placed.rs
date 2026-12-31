//! A question that code on a computer keeps the answer to: it asks again whenever an event says that the
//! answer may be another now, and follows what the new one was read from.
use std::collections::{BTreeMap, BTreeSet};

use abi::role::halo::{Event, FOLLOW, FollowAsk, MAX_PAGE, QUERY, QueryAsk};
use program::followed::answered_in;
use program::kernel::error_from;
use program::within::Sealed;
use program::{Ctx, Error, Interface, ProgramId, capacity, unexpected_reply, wrong_state};
use programs_role::{Query as Programs, Reply as Told};

use crate::{Answered, Op, Query, Rows};

/// The follows of a question are numbered apart from those that a program numbers itself: these bits of a
/// number say which of the question's follows it is.
const NUMBERED: u32 = 1 << 31;
const BITS: u32 = 8;

/// How long the line is in which a halo asks its node for one follow, at most: what servers before a node
/// take by default is 8 KiB.
const LINE: usize = 7 << 10;

type From = Result<Vec<Rows>, String>;

/// What the program that fills the role answers now. From here on an event that `is_of` says is of `id`
/// comes whenever that may be another: a row it was read from is written, a program that read one runs other
/// code, or another program fills the role. Asked again under its `id`, it is followed by what is so then.
pub async fn follow<I: Interface>(ctx: &Ctx, id: u32, query: &I::Query) -> Result<I::Reply, Error> {
    one(follow_each::<I>(ctx, id, std::slice::from_ref(query)).await?)
}

/// The same of several questions to one role, in their order, all under one `id`: an event of it says that
/// the answer to any of them may be another.
pub async fn follow_each<I: Interface>(
    ctx: &Ctx,
    id: u32,
    queries: &[I::Query],
) -> Result<Vec<Result<I::Reply, Error>>, Error> {
    let role = I::ROLE.unwrap_or(I::NAME);
    let roles = roles(ctx).await?;
    let filled = roles.answer.map_err(error_from)?;
    let filled = match abi::decode(&filled).map_err(error_from)? {
        Told::Filled(filled) => filled,
        other => return Err(unexpected_reply(&roster(ctx)?, "Filled", &other)),
    };
    let filler = filled.into_iter().find(|filled| filled.role == role);
    match filler {
        Some(filler) => told::<I>(ctx, id, &filler.program, queries, roles.from).await,
        None => {
            hears(ctx, id, vec![roles.from]).await?;
            Err(wrong_state(format!("no program fills the role {role}")))
        }
    }
}

/// As [`follow`], of the program an address names, whose answer may rest on who fills a role too.
pub async fn follow_of<I: Interface>(
    ctx: &Ctx,
    id: u32,
    program: &str,
    query: &I::Query,
) -> Result<I::Reply, Error> {
    let roles = roles(ctx).await?;
    let one_query = std::slice::from_ref(query);
    one(told::<I>(ctx, id, program, one_query, roles.from).await?)
}

fn one<R>(answers: Vec<Result<R, Error>>) -> Result<R, Error> {
    let first = answers.into_iter().next();
    first.unwrap_or_else(|| Err(wrong_state("nothing was asked")))
}

/// Whether an event is of the question followed as `id`.
pub fn is_of(event: &Event, id: u32) -> bool {
    match event {
        Event::Seeded { id: of, .. }
        | Event::Changed { id: of, .. }
        | Event::Unanswered { id: of, .. } => of >> BITS == first(id) >> BITS,
        Event::Placed { .. }
        | Event::Head { .. }
        | Event::Lane { .. }
        | Event::Unfinished { .. }
        | Event::Cut { .. } => false,
    }
}

pub(crate) fn first(id: u32) -> u32 {
    NUMBERED | (id << BITS)
}

fn roster(ctx: &Ctx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(abi::role::PROGRAMS)?.clone())
}

async fn roles(ctx: &Ctx) -> Result<Answered, Error> {
    asked(ctx, &roster(ctx)?, abi::encode(&Programs::Filled)).await
}

async fn told<I: Interface>(
    ctx: &Ctx,
    id: u32,
    program: &str,
    queries: &[I::Query],
    roles: From,
) -> Result<Vec<Result<I::Reply, Error>>, Error> {
    let mut from = vec![roles];
    let mut answers = Vec::with_capacity(queries.len());
    for query in queries {
        let told = asked(ctx, program, abi::encode(query)).await?;
        from.push(told.from);
        answers.push(told.answer);
    }
    let codes = asked(ctx, &roster(ctx)?, abi::encode(&Programs::Roster)).await?;
    from.push(codes.from);
    let hears = hears(ctx, id, from).await;
    let read = answers.into_iter().map(|answer| {
        let answer = answer.map_err(error_from)?;
        abi::decode(&answer).map_err(error_from)
    });
    let read: Vec<Result<I::Reply, Error>> = read.collect();
    match read.iter().all(Result::is_err) {
        true => Ok(read),
        false => hears.map(|()| read),
    }
}

async fn asked(ctx: &Ctx, program: &str, of: Vec<u8>) -> Result<Answered, Error> {
    let ask = QueryAsk {
        program: program.to_owned(),
        query: Sealed::of::<Op>(&Query::Ask { of }).bytes(),
    };
    let reply = ctx.call_raw(QUERY, abi::encode(&ask)).await?;
    let unread = || {
        wrong_state(format!(
            "{program} answers followed as this code can't read"
        ))
    };
    answered_in(&reply).ok_or_else(unread)
}

async fn hears(ctx: &Ctx, id: u32, from: Vec<From>) -> Result<(), Error> {
    for ask in follows(id, from)? {
        ctx.call_raw(FOLLOW, abi::encode(&ask)).await?;
    }
    Ok(())
}

fn follows(id: u32, from: Vec<From>) -> Result<Vec<FollowAsk>, Error> {
    let mut under: BTreeMap<ProgramId, BTreeSet<Vec<u8>>> = BTreeMap::new();
    for rows in from {
        let rows = rows.map_err(|why| {
            wrong_state(format!("nothing would say when this answer changes: {why}"))
        })?;
        for Rows {
            program,
            under: rows,
        } in rows
        {
            under.entry(program).or_default().extend(rows);
        }
    }
    let mut asks = Vec::new();
    for (program, rows) in under {
        for prefixes in in_lines(rows) {
            asks.push(FollowAsk {
                id: first(id) + asks.len() as u32,
                program: program.clone(),
                prefixes,
            });
        }
    }
    let most = 1 << BITS;
    match asks.len() > most {
        true => Err(capacity(format!(
            "one answer was read from rows that take {} follows, and a question has {most}",
            asks.len()
        ))),
        false => Ok(asks),
    }
}

/// Lines a server takes, none of which names more than the `MAX_PAGE` prefixes that a node takes in one.
fn in_lines(prefixes: BTreeSet<Vec<u8>>) -> Vec<Vec<Vec<u8>>> {
    let mut lines: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut room = 0;
    for prefix in prefixes {
        let takes = "prefix=&".len() + 2 * prefix.len();
        let is_full = (lines.last()).is_some_and(|line| line.len() >= MAX_PAGE as usize);
        if is_full || takes > room {
            lines.push(Vec::new());
            room = LINE;
        }
        room = room.saturating_sub(takes);
        if let Some(line) = lines.last_mut() {
            line.push(prefix);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_rows_are_followed_in_lines_a_server_and_a_node_take_and_too_many_are_refused() {
        let rows = |table: &str, count: u32| {
            let under = (0..count).map(|row| [table.as_bytes(), &row.to_be_bytes()].concat());
            vec![Ok(vec![Rows {
                program: "rooms".into(),
                under: under.collect(),
            }])]
        };
        let asks = follows(3, rows("seat/", 1000)).unwrap();
        assert_eq!(asks.len(), 1000 / MAX_PAGE as usize);
        let named = asks.iter().map(|ask| ask.prefixes.len());
        assert!(named.max().unwrap() <= MAX_PAGE as usize);
        let long = follows(3, rows(&"seat/".repeat(20), 1000)).unwrap();
        let lines = long.iter().map(|ask| {
            let takes = |prefix: &Vec<u8>| "prefix=&".len() + 2 * prefix.len();
            ask.prefixes.iter().map(takes).sum::<usize>()
        });
        assert!(lines.max().unwrap() <= LINE);
        let every: usize = asks.iter().map(|ask| ask.prefixes.len()).sum();
        assert_eq!(every, 1000);
        let numbers: BTreeSet<u32> = asks.iter().map(|ask| ask.id).collect();
        assert_eq!(numbers.len(), asks.len());
        assert_eq!(numbers.first(), Some(&first(3)));
        assert!(follows(3, rows("seat/", 100_000)).is_err());
    }
}
