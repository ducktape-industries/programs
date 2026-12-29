//! What is over: a task done, a room archived. That is its own program's fact, which it says as every
//! program says it to anyone, so it is asked again each time the program tells of the thing: what came to
//! its end by how it stands (`store::standings`), and what was put away by its leaving every list
//! (`store::things`). What is over is listed nowhere, and so nothing filed under it is met there either, at
//! any depth, whether that goes on or not. All of it keeps its place, its registration and what is filed
//! under it, so going on again it is back where it was with all it holds.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx};
use store::standings::{self, Standing};
use store::things::{self, Thing};

use crate::levels;
use crate::names::NAMES;
use crate::registered::moved_rest;
use crate::state::{OVER, REGISTERED, beneath};
use crate::{Child, address};

type Key = (String, String);
type Path = Vec<String>;
type Paths = BTreeMap<Path, Key>;

pub(crate) fn is_over(ctx: &QueryCtx, child: &Child) -> Result<bool, Error> {
    match child {
        Child::Folder(_) => Ok(false),
        Child::Entry(filed) => Ok(OVER.has(ctx, &address::read(filed)?.key())),
    }
}

/// Asks a program how these things of its own stand.
pub(crate) fn ask(ctx: &ExecCtx, program: &str, things: Vec<Key>) -> Result<(), Error> {
    let paths = paths_of(ctx, things)?;
    let over = over_among(ctx, program, &paths)?;
    note(ctx, &paths, &over)
}

/// Asks after a page of all that is registered. A program that refuses to say holds up no other: its
/// things go on until it next tells of them.
pub(crate) fn ask_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = REGISTERED.batch(ctx, after.as_deref(), limit)?;
    let mut by_program: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, _) in walked.rows {
        by_program.entry(key.0.clone()).or_default().push(key);
    }
    for (program, things) in by_program {
        let paths = paths_of(ctx, things)?;
        let over = over_among(ctx, &program, &paths).unwrap_or_default();
        note(ctx, &paths, &over)?;
    }
    Ok(walked.next)
}

/// Puts away each thing that is over and still listed, as an earlier build left the ones under which
/// something goes on.
pub(crate) fn put_away_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = OVER.batch(ctx, after.as_deref(), limit)?;
    for (key, ()) in walked.rows {
        levels::settle(ctx, &key)?;
    }
    Ok(walked.next)
}

/// What a program is asked of: a thing for a few accounts alone sits nowhere, so not of that.
fn paths_of(ctx: &QueryCtx, things: Vec<Key>) -> Result<Paths, Error> {
    let mut paths = Paths::new();
    for key in things {
        let registered = REGISTERED.get(ctx, &key)?;
        let is_everyones = registered.is_some_and(|registered| registered.members.is_empty());
        let address = address::spelled(&key.0, &key.1).filter(|_| is_everyones);
        if let Some((_, path)) = address.and_then(|address| ducklink::parts(&address)) {
            paths.insert(path, key);
        }
    }
    Ok(paths)
}

fn over_among(ctx: &QueryCtx, program: &str, paths: &Paths) -> Result<BTreeSet<Path>, Error> {
    if paths.is_empty() {
        return Ok(BTreeSet::new());
    }
    let program = NAMES.now(ctx, program)?;
    let asked: Vec<Path> = paths.keys().cloned().collect();
    let standings = standings::asked_each(ctx, &program, asked.clone())?;
    let things = things::asked_each(ctx, &program, asked)?;
    let came_to_its_end = |standing: Standing| standing.stage.is_over();
    let ended = (standings.into_iter())
        .filter_map(|(path, standing)| standing.is_some_and(came_to_its_end).then_some(path));
    let put_away =
        (things.into_iter()).filter_map(|(path, thing)| was_put_away(&thing).then_some(path));
    Ok(ended.chain(put_away).collect())
}

/// One that leaves every list and is not named either is not for the workspace to read, which says
/// nothing of whether it goes on.
fn was_put_away(thing: &Thing) -> bool {
    thing.leaves_lists & !thing.title.is_empty()
}

fn note(ctx: &ExecCtx, paths: &Paths, over: &BTreeSet<Path>) -> Result<(), Error> {
    (paths.iter()).try_for_each(|(path, key)| stands(ctx, key, over.contains(path)))
}

fn stands(ctx: &ExecCtx, key: &Key, is_over: bool) -> Result<(), Error> {
    match (OVER.has(ctx, key), is_over) {
        (false, true) => OVER.insert(ctx, key),
        (true, false) => OVER.remove(ctx, key),
        (true, true) | (false, false) => {}
    }
    levels::settle(ctx, key)
}

pub(crate) fn let_go(ctx: &ExecCtx, key: &Key) -> Result<(), Error> {
    match OVER.has(ctx, key) {
        true => stands(ctx, key, false),
        false => Ok(()),
    }
}

pub(crate) fn carry(ctx: &ExecCtx, program: &str, from: &str, to: &str) -> Result<(), Error> {
    let at = (program.to_owned(), from.to_owned());
    let below = (program.to_owned(), format!("{from}/"));
    let mut over = OVER.scan(ctx, beneath(OVER.key(&below)))?;
    over.extend(OVER.has(ctx, &at).then_some(at));
    for before in over {
        let Some(rest) = moved_rest(&before.1, from, to) else {
            continue;
        };
        OVER.remove(ctx, &before);
        OVER.insert(ctx, &(program.to_owned(), rest));
    }
    Ok(())
}
