//! What forge tells of each event it makes: CI, the change's conversation, the notifications role
//! and the subscriptions role (`announced.rs`), and each program whose watch is kept from before,
//! until it is dropped (DropWatch, Watch with an empty deliver, Unwatch).
use ::program::{Error, ExecCtx, ProgramId, Reply, invalid, not_found};
use gitcore::{Link, Objects};

use crate::objects::ObjectStore;
use crate::ops::refusal_of;
use crate::state::OPEN_CHANGES_BY_SOURCE;
use crate::state::{WATCHERS, load_repo, repo_hash, resolve};
use crate::{Principal, Revision, Watched};

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    if !deliver.is_empty() {
        return Err(invalid(
            "forge takes no new watch: subscribe at the subscriptions role to a repository's, a change's, a ref's or a commit's duck:// path; an empty deliver drops a watch kept from before",
        ));
    }
    WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn drop_kept(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    WATCHERS.remove(ctx, &program);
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

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    if let Some(deliver) = WATCHERS.get(ctx, &from)? {
        WATCHERS.remove(ctx, &from);
        WATCHERS.put(ctx, &to, &deliver);
    }
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    crate::ci::tell(ctx, event)?;
    crate::conversation::tell(ctx, event)?;
    crate::told::heard(ctx, event)?;
    for (program, deliver) in WATCHERS.all(ctx)? {
        let told = [deliver, abi::encode(event)].concat();
        ctx.emit_raw(program, told, Reply::Wanted);
    }
    crate::announced::announce(ctx, event)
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
    let named = ObjectStore::new(ctx).link(&commit).map_err(refusal_of)?;
    if !matches!(named, Some(Link::Commit(_))) {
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
