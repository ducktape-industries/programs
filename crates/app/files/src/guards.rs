//! Guarded paths, kind `files.path`: a row only where an owner narrowed who writes a path and
//! everything beneath it. Each write rewrites the nearest row at or above the path it touches, so
//! the kernel's guard decides it by that row's policy; with no row at or above, anyone writes.
//! What an account makes beneath a program's root has a row as it is made: the account's own, and,
//! for a file whose meta names the program that takes it out, that program's to write too.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, Party, QueryCtx, Range, Reply, not_found, unauthorized, wrong_state,
};

use identity_contract::AsksAccount as _;
use ownership_contract::{Adopted, Rule, Writers};

use crate::gate::resource;
use crate::paths::{Roots, change_path, join, segments};
use crate::queries::NO_PATH_OF_FILES;
use crate::sight::Sight;
use crate::state::{GUARDED, PathGuard};
use crate::{AccountNumber, Op, PageRequest, PageRows, TAKEN_OUT_BY};

pub(crate) fn nearest(
    ctx: &QueryCtx,
    segments: &[String],
) -> Result<Option<(String, PathGuard)>, Error> {
    for len in (1..=segments.len()).rev() {
        let path = join(&segments[..len]);
        if let Some(row) = GUARDED.get(ctx, &path)? {
            return Ok(Some((path, row)));
        }
    }
    Ok(None)
}

pub(crate) fn touch(ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
    if let Some((path, row)) = nearest(ctx, segments)? {
        GUARDED.put(ctx, &path, &PathGuard { rev: row.rev + 1 });
    }
    Ok(())
}

pub(crate) fn at_or_beneath(
    ctx: &QueryCtx,
    segments: &[String],
) -> Result<Vec<(String, PathGuard)>, Error> {
    let path = join(segments);
    let mut rows: Vec<_> = GUARDED
        .get(ctx, &path)?
        .map(|row| (path.clone(), row))
        .into_iter()
        .collect();
    rows.extend(GUARDED.scan(ctx, Range::prefix(keys_beneath(&path)))?);
    Ok(rows)
}

fn keys_beneath(path: &str) -> Vec<u8> {
    let mut beneath = GUARDED.key(&());
    beneath.extend_from_slice(path.trim_end_matches('/').as_bytes());
    beneath.push(b'/');
    beneath
}

pub(crate) fn beneath(
    ctx: &QueryCtx,
    path: &str,
    page: &PageRequest,
) -> Result<PageRows<String>, Error> {
    let folder = match path.trim_end_matches('/') {
        "" => "/",
        folder => folder,
    };
    let path = join(&segments(folder)?);
    let listing = page.listing(ctx, PageRequest::scope_of(&path))?;
    let mut rows = GUARDED.scan(ctx, listing.scan_ahead(&keys_beneath(&path)))?;
    let more = rows.len() as u64 > listing.limit();
    if more {
        rows.pop();
    }
    let last = rows.last().map(|(guarded, _)| GUARDED.key(guarded));
    let sight = Sight::of(ctx);
    let mut seen = Vec::with_capacity(rows.len());
    for (guarded, _) in rows {
        if !sight.hides(&segments(&guarded)?)? {
            seen.push(guarded);
        }
    }
    Ok(listing.page(seen, last.filter(|_| more)).into())
}

pub(crate) fn taken_out_by(meta: &BTreeMap<String, String>) -> Option<&str> {
    let program = meta.get(TAKEN_OUT_BY)?.as_str();
    ::program::is_id(program).then_some(program)
}

pub(crate) fn claim_carried(
    ctx: &ExecCtx,
    roots: &Roots,
    by: AccountNumber,
    segments: &[String],
    taken_out_by: Option<&str>,
) -> Result<(), Error> {
    let path = join(segments);
    if !roots.carried(segments) || GUARDED.has(ctx, &path) {
        return Ok(());
    }
    let is_ownership_kept = ctx.env().role(abi::role::OWNERSHIP).is_ok();
    let Some(program) = taken_out_by.filter(|_| is_ownership_kept) else {
        GUARDED.put(ctx, &path, &PathGuard { rev: 0 });
        return Ok(());
    };
    // written with no claim, so the record is the one `Adopt` makes and not the account's default
    let key = GUARDED.key(&path);
    ctx.set(key.clone(), abi::encode(&PathGuard { rev: 0 }));
    let owner = ownership_contract::Party::Account(by);
    let program = ownership_contract::Party::Program(program.to_owned());
    let rule = Rule::List {
        at: format!("what {owner} put for {program} to take out"),
        write: Writers::Listed(vec![program]),
        by: owner.clone(),
    };
    let claim = Adopted {
        key,
        owner,
        kind: GUARDED.kind().map(str::to_owned),
        rule,
    };
    ownership_contract::adopt(ctx, vec![claim])
}

pub(crate) fn replace(ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
    touch(ctx, segments)?;
    let path = join(segments);
    for (beneath, _) in at_or_beneath(ctx, segments)? {
        if beneath != path {
            GUARDED.remove(ctx, &beneath);
        }
    }
    Ok(())
}

pub(crate) fn remove(ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
    touch(ctx, segments)?;
    for (path, _) in at_or_beneath(ctx, segments)? {
        GUARDED.remove(ctx, &path);
    }
    Ok(())
}

pub(crate) fn rename(
    ctx: &ExecCtx,
    from: &[String],
    to: &[String],
    alone: bool,
) -> Result<(), Error> {
    if let Some((path, _)) = at_or_beneath(ctx, to)?.into_iter().next() {
        return Err(wrong_state(format!(
            "{path} keeps a guard of its own: Unguard it before moving a path there"
        )));
    }
    touch(ctx, from)?;
    touch(ctx, to)?;
    let moved = at_or_beneath(ctx, from)?;
    if moved.is_empty() {
        return Ok(());
    }
    let (old, new) = (join(from), join(to));
    if !alone {
        return Err(wrong_state(format!(
            "{old} keeps guards beneath it, whose owners and policies move only once this commit \
             ends: move it in a commit of its own, then write there"
        )));
    }
    let ownership = ctx.env().role(abi::role::OWNERSHIP).ok().cloned();
    let mut vacated = Vec::with_capacity(moved.len());
    for (path, row) in moved {
        let landed = format!("{new}{}", &path[old.len()..]);
        GUARDED.put(ctx, &path, &PathGuard { rev: row.rev + 1 });
        ctx.set(GUARDED.key(&landed), abi::encode(&row));
        if let Some(role) = &ownership {
            let carried = ownership_contract::Op::Moved {
                from_key: GUARDED.key(&path),
                to_key: GUARDED.key(&landed),
            };
            ctx.emit(role.clone(), &carried, Reply::None);
        }
        vacated.push(path);
    }
    let files = ctx.env().program.clone();
    ctx.emit(files, &Op::Vacate { paths: vacated }, Reply::None);
    Ok(())
}

pub(crate) fn vacate(ctx: &ExecCtx, paths: Vec<String>) -> Result<(), Error> {
    if !identity_contract::by_itself(ctx)? {
        return Err(unauthorized(
            "files alone vacates the guards a move carried away, in its own message",
        ));
    }
    for path in paths {
        GUARDED.remove(ctx, &path);
    }
    Ok(())
}

pub(crate) fn guard(ctx: &ExecCtx, path: String) -> Result<(), Error> {
    let segments = change_path(&path)?;
    let path = join(&segments);
    let roots = Roots::read(ctx)?;
    let by = ctx.env().sender.as_ref().and_then(|by| by.account());
    crate::homes::record_those_made_before(ctx, &roots)?;
    crate::homes::settle(ctx, &roots, &segments, by)?;
    let owner = (resource(ctx, &path)?.owner).ok_or_else(|| nothing_owns(&path))?;
    let env = ctx.env();
    let theirs = match &owner {
        Party::Account(number) => env.sender.as_ref().and_then(|by| by.account()) == Some(*number),
        Party::Program(program) => ctx.sent_by(program).is_ok(),
    };
    if !theirs {
        let next = match &owner {
            Party::Account(number) => ctx.ask_account_to_sign(*number, "this op")?,
            Party::Program(program) => format!("Only {program} itself sends this op"),
        };
        return Err(unauthorized(format!(
            "{path} is {}'s: its owner alone guards it. {next}",
            party(&owner)
        )));
    }
    if !GUARDED.has(ctx, &path) {
        GUARDED.put(ctx, &path, &PathGuard { rev: 0 });
    }
    Ok(())
}

pub(crate) fn nothing_owns(path: &str) -> Error {
    not_found(format!(
        "nothing owns {path}: nothing is there yet. {NO_PATH_OF_FILES}"
    ))
}

pub(crate) fn unguard(ctx: &ExecCtx, path: String) -> Result<(), Error> {
    let path = join(&change_path(&path)?);
    if GUARDED.has(ctx, &path) {
        GUARDED.remove(ctx, &path);
    }
    Ok(())
}

pub(crate) fn owner(ctx: &QueryCtx, path: &str) -> Result<Option<Party>, Error> {
    let path = join(&change_path(path)?);
    Ok(resource(ctx, &path)?.owner)
}

pub(crate) fn named(path: &str) -> Result<String, Error> {
    Ok(join(&change_path(path)?))
}

pub(crate) fn guarded(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let segments = change_path(path)?;
    Ok(nearest(ctx, &segments)?.map(|(path, _)| path))
}

/// The nearest guarded folder over a path, whose policy says who writes there once the path has no guard of
/// its own.
pub(crate) fn guards_above(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let segments = change_path(path)?;
    let above = segments.split_last().map_or(&[][..], |(_, above)| above);
    Ok(nearest(ctx, above)?.map(|(path, _)| path))
}

fn party(party: &Party) -> String {
    match party {
        Party::Account(number) => format!("account {number}"),
        Party::Program(program) => format!("program {program}"),
    }
}
