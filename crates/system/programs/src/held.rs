//! The code programs names, held on lines of its own for as long as it names it: what each change
//! that waits brings, and what each name runs or draws and ran or drew just before.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, ProgramId, code};
use borsh::BorshSerialize;

use crate::Change;
use crate::rules::{At, Roster};

const WAITS: &[u8] = b"waits/";
const RUNS: &[u8] = b"runs/";
const BEFORE: &[u8] = b"before/";

fn line(of: &[u8], named: &impl BorshSerialize) -> Vec<u8> {
    [of.to_vec(), abi::encode(named)].concat()
}

fn hold(ctx: &ExecCtx, line: Vec<u8>, blob: BlobId) -> Result<(), Error> {
    match ctx.blob_hold_on(blob, line.clone()) {
        Err(refused) if refused.code == code::NOT_FOUND => {
            ctx.blob_release_lines(line);
            Ok(())
        }
        held => held,
    }
}

pub(crate) fn waits(ctx: &ExecCtx, at: &At, change: &Change) -> Result<(), Error> {
    match change.code() {
        Some(code) => hold(ctx, line(WAITS, at), code),
        None => Ok(()),
    }
}

pub(crate) fn waits_no_more(ctx: &ExecCtx, at: &At) {
    ctx.blob_release_lines(line(WAITS, at));
}

pub(crate) fn landed(ctx: &ExecCtx, before: &Roster, after: &Roster) -> Result<(), Error> {
    let ran = codes(before);
    let runs = codes(after);
    for (name, code) in &runs {
        let was = ran.get(name);
        if was == Some(code) {
            continue;
        }
        if let Some(was) = was {
            hold(ctx, line(BEFORE, name), *was)?;
        }
        hold(ctx, line(RUNS, name), *code)?;
    }
    for name in ran.keys().filter(|name| !runs.contains_key(*name)) {
        ctx.blob_release_lines(line(RUNS, name));
        ctx.blob_release_lines(line(BEFORE, name));
    }
    Ok(())
}

fn codes(roster: &Roster) -> BTreeMap<&ProgramId, BlobId> {
    let programs = roster.programs.iter();
    let views = roster.views.iter();
    programs
        .map(|(name, entry)| (name, entry.code))
        .chain(views.map(|(name, view)| (name, view.view)))
        .collect()
}
