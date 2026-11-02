//! Watchers: programs told of every ref forge moves, every change it opens, closes or merges,
//! every dispatch a writer sends and every status a reporter sets, each event a message of its own
//! (`deliver ++ borsh(Watched)`) whose refusal never fails forge's write.
use ::program::{Error, ExecCtx, ProgramId, Renames, Reply, invalid, not_found};
use gitcore::{Kind, Objects};

use crate::contract::{Principal, Revision, Watched};
use crate::objects::ObjectStore;
use crate::ops::refusal_of;
use crate::state::{WATCHERS, load_repo, repo_hash, resolve};

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    match deliver.is_empty() {
        true => WATCHERS.remove(ctx, &program),
        false => WATCHERS.put(ctx, &program, &deliver),
    }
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
    let encoded = abi::encode(event);
    for (program, deliver) in WATCHERS.all(ctx)? {
        let mut payload = deliver;
        payload.extend_from_slice(&encoded);
        ctx.emit_raw(program, payload, Reply::Wanted);
    }
    Ok(())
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
