//! Watchers: programs told of every ref forge moves, every change it opens, edits, reviews, moves
//! the head of, closes or merges, every dispatch and every status, each event a message of its
//! own (`deliver ++ borsh(Watched)`) whose refusal never fails forge's write.
use ::program::{Error, ExecCtx, ProgramId, Reply, invalid, not_found};
use gitcore::{Kind, Objects};
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;

use crate::objects::ObjectStore;
use crate::ops::refusal_of;
use crate::state::OPEN_CHANGES_BY_SOURCE;
use crate::state::{WATCHERS, load_repo, repo_hash, resolve};
use crate::{Principal, Revision, Watched};

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    match deliver.is_empty() {
        true => WATCHERS.remove(ctx, &program),
        false => WATCHERS.put(ctx, &program, &deliver),
    }
    Ok(())
}

pub(crate) fn unwatch(ctx: &ExecCtx, program: ProgramId) -> Result<(), Error> {
    let roster = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::Program(program.clone());
    let runs =
        match ctx.query::<programs_contract::Query, programs_contract::Reply>(&roster, &asked)? {
            programs_contract::Reply::Program { entry, .. } => entry.is_some(),
            other => return Err(::program::unexpected_reply(&roster, "Program", &other)),
        };
    if runs {
        return Err(::program::wrong_state(format!(
            "{program} runs: forge unwatches only a program that no longer runs"
        )));
    }
    WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let only = Some(from.to_owned());
    follow(ctx, &Renames::of(from, to), only.clone(), only)
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    let mut range = WATCHERS.prefix_of(&());
    if let Some(first) = first {
        range.start = WATCHERS.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([WATCHERS.key(&last), vec![0]].concat());
    }
    for (program, deliver) in WATCHERS.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        WATCHERS.remove(ctx, &program);
        if !WATCHERS.has(ctx, to) {
            WATCHERS.put(ctx, to, &deliver);
        }
    }
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    crate::ci::heard(ctx, event)?;
    crate::conversation::tell(ctx, event)?;
    crate::told::heard(ctx, event)?;
    let encoded = abi::encode(event);
    for (program, deliver) in WATCHERS.all(ctx)? {
        let mut payload = deliver;
        payload.extend_from_slice(&encoded);
        ctx.emit_raw(program, payload, Reply::Wanted);
    }
    Ok(())
}

pub(crate) fn heads_moved(
    ctx: &ExecCtx,
    repo: &str,
    branch: &[u8],
    head: &str,
) -> Result<(), Error> {
    crate::state::index_open_changes_by_source_once(ctx, repo)?;
    let sourced = OPEN_CHANGES_BY_SOURCE.prefix_of(&(repo.to_owned(), branch.to_vec()));
    for (_, _, n) in OPEN_CHANGES_BY_SOURCE.scan(ctx, sourced)? {
        head_moved(ctx, repo, n, head)?;
    }
    Ok(())
}

pub(crate) fn head_moved(ctx: &ExecCtx, repo: &str, n: u64, head: &str) -> Result<(), Error> {
    let event = Watched::Head {
        repo: repo.to_owned(),
        n,
        head: head.to_owned(),
        by: ctx.env().sender.clone(),
    };
    tell(ctx, &event)?;
    crate::line::source_moved(ctx, repo, n, head)
}

pub(crate) fn dispatch(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    event_type: String,
    payload: Vec<u8>,
    at: &Revision,
) -> Result<(), Error> {
    let record = load_repo(ctx, repo)?;
    if event_type.is_empty() {
        return Err(invalid(
            "a dispatch names its event_type, which a workflow's on.dispatch matches",
        ));
    }
    let placed = match at {
        Revision::Ref(reference) => reference.starts_with(b"refs/heads/"),
        Revision::Oid(_) => true,
    };
    if !placed {
        return Err(invalid(
            "a dispatch's at is a branch under refs/heads/ or a full commit id forge holds",
        ));
    }
    let commit = resolve(ctx, repo, at, repo_hash(&record))?;
    let held = ObjectStore::new(ctx).get(&commit).map_err(refusal_of)?;
    if held.is_none_or(|object| object.kind != Kind::Commit) {
        return Err(not_found(format!(
            "{repo} holds no commit {commit}: dispatch at a branch or at a full commit id forge holds"
        )));
    }
    let event = Watched::Dispatched {
        repo: repo.to_owned(),
        event_type,
        payload,
        commit: commit.to_hex(),
        by: actor.clone(),
    };
    tell(ctx, &event)
}
