//! Guarded paths, kind `files.path`: a row only where an owner narrowed who writes a path and
//! everything beneath it. Each write rewrites the nearest row at or above the path it touches, so
//! the kernel's guard decides it by that row's policy; with no row at or above, anyone writes.
//! What an account makes beneath a program's root has a row as it is made: the account's own, and,
//! for a file whose meta names the program that takes it out, that program's to write too.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    Error, ExecCtx, Party, QueryCtx, Range, Reply, not_found, unauthorized, wrong_state,
};

use identity_role::AsksAccount as _;
use ownership_role::{Recorded, Rule, Whose, Writers};

use crate::gate::resource;
use crate::paths::{Nearest, Roots, change_path, join, segments, with_rows_below};
use crate::queries::NO_PATH_OF_FILES;
use crate::sight::Sight;
use crate::state::{GUARDED, PathGuard};
use crate::{AccountNumber, Op, PageRequest, PageRows, TAKEN_OUT_BY};

fn nearest_of(
    ctx: &QueryCtx,
    nearest: &mut Nearest,
    segments: &[String],
) -> Result<Option<String>, Error> {
    nearest.at_or_above(segments, |path| Ok(GUARDED.has(ctx, path)))
}

fn nearest(ctx: &QueryCtx, segments: &[String]) -> Result<Option<String>, Error> {
    nearest_of(ctx, &mut Nearest::default(), segments)
}

/// The guards one commit meets, each looked up and rewritten once however many of its paths it decides.
#[derive(Default)]
pub(crate) struct Guards {
    nearest: Nearest,
    rewritten: BTreeSet<String>,
    /// The paths that may have a guard below them: a namespace root may before it stands, so what is
    /// at a path does not say.
    above_one: BTreeSet<String>,
}

pub(crate) fn touch(ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
    Guards::default().touch(ctx, segments)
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

impl Guards {
    pub(crate) fn over(ctx: &QueryCtx, named: &BTreeSet<Vec<String>>) -> Guards {
        let paths: Vec<String> = named.iter().map(|path| join(path)).collect();
        let paths = paths.iter().map(String::as_str);
        Guards {
            above_one: with_rows_below(ctx, GUARDED.prefix(), paths),
            ..Guards::default()
        }
    }

    pub(crate) fn touch(&mut self, ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
        let Some(path) = nearest_of(ctx, &mut self.nearest, segments)? else {
            return Ok(());
        };
        if self.rewritten.contains(&path) {
            return Ok(());
        }
        if let Some(row) = GUARDED.get(ctx, &path)? {
            GUARDED.put(ctx, &path, &PathGuard { rev: row.rev + 1 });
        }
        self.rewritten.insert(path);
        Ok(())
    }

    fn beneath(&self, ctx: &QueryCtx, path: &str) -> Result<Vec<(String, PathGuard)>, Error> {
        match self.above_one.contains(path) {
            true => GUARDED.scan(ctx, Range::prefix(keys_beneath(path))),
            false => Ok(Vec::new()),
        }
    }

    fn at_or_beneath(
        &self,
        ctx: &QueryCtx,
        segments: &[String],
    ) -> Result<Vec<(String, PathGuard)>, Error> {
        let path = join(segments);
        let own = GUARDED.get(ctx, &path)?.map(|row| (path.clone(), row));
        let mut rows: Vec<_> = own.into_iter().collect();
        rows.extend(self.beneath(ctx, &path)?);
        Ok(rows)
    }

    fn added(&mut self, segments: &[String]) {
        self.nearest = Nearest::default();
        let folders = (1..segments.len()).map(|len| join(&segments[..len]));
        self.above_one.extend(folders);
    }

    fn drop_all(&mut self, ctx: &ExecCtx, rows: Vec<(String, PathGuard)>) {
        if rows.is_empty() {
            return;
        }
        self.nearest = Nearest::default();
        for (path, _) in rows {
            self.rewritten.remove(&path);
            GUARDED.remove(ctx, &path);
        }
    }

    pub(crate) fn claim_carried(
        &mut self,
        ctx: &ExecCtx,
        roots: &Roots,
        by: AccountNumber,
        segments: &[String],
        taken_out_by: Option<&str>,
    ) -> Result<(), Error> {
        let path = join(segments);
        let needs_a_claim = roots.carried(segments) && !GUARDED.has(ctx, &path);
        if !needs_a_claim {
            return Ok(());
        }
        self.added(segments);
        let is_ownership_kept = ctx.env().role(abi::role::OWNERSHIP).is_ok();
        let Some(program) = taken_out_by.filter(|_| is_ownership_kept) else {
            GUARDED.put(ctx, &path, &PathGuard { rev: 0 });
            return Ok(());
        };
        let key = GUARDED.key(&path);
        ctx.set(key.clone(), abi::encode(&PathGuard { rev: 0 }));
        let owner = ownership_role::Party::Account(by);
        let program = ownership_role::Party::Program(program.to_owned());
        let rule = Rule::List {
            at: format!("what {owner} put for {program} to take out"),
            write: Writers::Listed(vec![program]),
            by: owner.clone(),
        };
        let kind = GUARDED.kind().map(str::to_owned);
        let whose = Whose::Of { owner, kind, rule };
        ownership_role::record(ctx, vec![Recorded { key, whose }])
    }

    pub(crate) fn replace(&mut self, ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
        self.touch(ctx, segments)?;
        let gone = self.beneath(ctx, &join(segments))?;
        self.drop_all(ctx, gone);
        Ok(())
    }

    pub(crate) fn remove(&mut self, ctx: &ExecCtx, segments: &[String]) -> Result<(), Error> {
        self.touch(ctx, segments)?;
        let gone = self.at_or_beneath(ctx, segments)?;
        self.drop_all(ctx, gone);
        Ok(())
    }

    pub(crate) fn rename(
        &mut self,
        ctx: &ExecCtx,
        from: &[String],
        to: &[String],
        alone: bool,
    ) -> Result<(), Error> {
        if let Some((path, _)) = self.at_or_beneath(ctx, to)?.into_iter().next() {
            return Err(wrong_state(format!(
                "{path} keeps a guard of its own: Unguard it before moving a path there"
            )));
        }
        self.touch(ctx, from)?;
        self.touch(ctx, to)?;
        let moved = self.at_or_beneath(ctx, from)?;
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
        let mut carried = Vec::with_capacity(moved.len());
        let mut vacated = Vec::with_capacity(moved.len());
        for (path, row) in moved {
            let landed = format!("{new}{}", &path[old.len()..]);
            GUARDED.put(ctx, &path, &PathGuard { rev: row.rev + 1 });
            let key = GUARDED.key(&landed);
            ctx.set(key.clone(), abi::encode(&row));
            let whose = Whose::MovedFrom(GUARDED.key(&path));
            carried.push(Recorded { key, whose });
            vacated.push(path);
        }
        let is_ownership_kept = ctx.env().role(abi::role::OWNERSHIP).is_ok();
        if is_ownership_kept {
            ownership_role::record(ctx, carried)?;
        }
        let files = ctx.env().program.clone();
        ctx.emit(files, &Op::Vacate { paths: vacated }, Reply::None);
        Ok(())
    }
}

pub(crate) fn vacate(ctx: &ExecCtx, paths: Vec<String>) -> Result<(), Error> {
    if !identity_role::by_itself(ctx)? {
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
    let path = named(&path)?;
    if GUARDED.has(ctx, &path) {
        GUARDED.remove(ctx, &path);
    }
    Ok(())
}

/// Whose a path is, to a reader: nobody's where a sealed folder keeps it from them.
pub(crate) fn owner_shown(ctx: &QueryCtx, path: &str) -> Result<Option<Party>, Error> {
    match crate::sight::hidden(ctx, path)? {
        true => Ok(None),
        false => owner(ctx, path),
    }
}

pub(crate) fn owner(ctx: &QueryCtx, path: &str) -> Result<Option<Party>, Error> {
    let path = named(path)?;
    Ok(resource(ctx, &path)?.owner)
}

pub(crate) fn named(path: &str) -> Result<String, Error> {
    Ok(join(&change_path(path)?))
}

pub(crate) fn guarded(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let segments = change_path(path)?;
    nearest(ctx, &segments)
}

/// The nearest guarded folder over a path, whose policy says who writes there once the path has no guard of
/// its own.
pub(crate) fn guards_above(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let segments = change_path(path)?;
    let above = segments.split_last().map_or(&[][..], |(_, above)| above);
    nearest(ctx, above)
}

fn party(party: &Party) -> String {
    match party {
        Party::Account(number) => format!("account {number}"),
        Party::Program(program) => format!("program {program}"),
    }
}
