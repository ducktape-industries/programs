//! The files harness runs its agents by: settings and prompts, the network's context, a room's
//! rules, tool files. No block reads what a file holds, so a frame about to read some first `take`s
//! them, as a copy harness keeps by path until the file changes.
use std::collections::BTreeSet;

use ::program::{BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, all, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_trait::{Found, Newest, Snapshot, file_at, read_here, read_newest};
use identity_role::AccountNumber;
use store::Map;

use crate::agents::{Agent, harnessed_agent};
use crate::room_rules::Bound;
use crate::state::LOOKING;
use crate::threads::lasting;
use crate::{Op, ThreadRow};

pub(crate) const COPIES: Map<String, Copy> = Map::new("file-copy/");

const KIND: &str = "harness-file";

/// What harness last took of the file `file`: its bytes, or why they did not read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Copy {
    pub file: BlobId,
    pub taken: Taken,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Taken {
    Kept(BlobId),
    Failed { code: String, why: String },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Unread {
    pub path: String,
    pub file: BlobId,
}

// whether harness keeps a copy of the file `file`, the one the path named when it was taken
pub(crate) fn has(ctx: &QueryCtx, path: &str, file: BlobId) -> Result<bool, Error> {
    let copy = COPIES.get(ctx, &path.to_owned())?;
    Ok(copy.is_some_and(|copy| copy.file == file && matches!(copy.taken, Taken::Kept(_))))
}

// a path's bytes and the snapshot they are of: harness's copy, where it is of the file the path
// names, else as files answers a query. An op, which files answers no bytes, goes by the last copy
// of a file that changed since the op took it
pub(crate) fn read(
    ctx: &QueryCtx,
    path: &str,
    at: Option<Snapshot>,
) -> Result<(Snapshot, Vec<u8>), Error> {
    let copy = COPIES.get(ctx, &path.to_owned())?;
    let named = file_at(ctx, path, at)?;
    let at = named.map(|found| found.snapshot).or(at);
    let (Some(copy), Some(Found { snapshot, file })) = (copy, named) else {
        return read_here(ctx, path, at);
    };
    let is_of_it = copy.file == file;
    match copy.taken {
        Taken::Kept(body) if is_of_it || ctx.in_op() => match ctx.blob_get(body) {
            Some(kept) => Ok((snapshot, kept.body)),
            None => read_here(ctx, path, at),
        },
        Taken::Failed { code, why } if is_of_it => {
            read_here(ctx, path, at).map_err(|_| Error::new(code, why))
        }
        Taken::Kept(_) | Taken::Failed { .. } => read_here(ctx, path, at),
    }
}

/// The snapshot files is at now, in which every path reads as it is now.
pub(crate) fn head(ctx: &QueryCtx) -> Result<Snapshot, Error> {
    files_trait::resolved(ctx, None)?.ok_or_else(|| not_found("files holds no snapshot yet"))
}

// those of these paths whose file, as it is now, harness has no copy of
pub(crate) fn unread(
    ctx: &ExecCtx,
    paths: impl IntoIterator<Item = String>,
) -> Result<Vec<Unread>, Error> {
    let mut unread = Vec::new();
    let mut seen = BTreeSet::new();
    for path in paths {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Ok(Some(Found { file, .. })) = file_at(ctx, &path, None) else {
            continue;
        };
        if !has(ctx, &path, file)? {
            unread.push(Unread { path, file });
        }
    }
    Ok(unread)
}

// reads each outside the block and keeps its copy, or why it did not read
pub(crate) async fn take(ctx: &Ctx, unread: Vec<Unread>) -> Result<(), Error> {
    let taken = all(unread.iter().map(|one| copied(ctx, &one.path))).await;
    taken.into_iter().collect()
}

async fn copied(ctx: &Ctx, path: &str) -> Result<(), Error> {
    let newest = read_newest(ctx, path).await?;
    let path = path.to_owned();
    let line = COPIES.key(&path);
    let Some(Newest { found, bytes }) = newest else {
        ctx.blob_release_lines(line);
        COPIES.remove(ctx, &path);
        return Ok(());
    };
    let taken = match bytes {
        Ok(bytes) => Taken::Kept(ctx.blob_put_on(HashKind::Sha256, KIND, bytes, line)?),
        Err(error) => {
            ctx.blob_release_lines(line);
            Taken::Failed {
                code: error.code.to_string(),
                why: error.message,
            }
        }
    };
    let file = found.file;
    COPIES.put(ctx, &path, &Copy { file, taken });
    Ok(())
}

// takes what a conversation goes on by, noting that it waits (`LOOKING`), so that new code wakes one
// a harness update cut off here. Another frame of the conversation leaves its next request to this
// one, so its caller asks for it next and refuses nothing
pub(crate) async fn ready_for(ctx: &Ctx, thread: u64, paths: Vec<String>) -> Result<(), Error> {
    let noted_by_another = crate::pictures::looking(ctx, thread)?;
    let waits = !unread(ctx, paths.iter().cloned())?.is_empty();
    if noted_by_another || !waits {
        return ready(ctx, paths).await;
    }
    LOOKING.put(ctx, &thread, &ctx.env().height);
    let taken = ready(ctx, paths).await;
    LOOKING.remove(ctx, &thread);
    taken
}

// takes what a conversation's next request reads; another frame of the conversation waits on it
pub(crate) async fn take_for(ctx: &Ctx, thread: u64, unread: Vec<Unread>) -> Result<(), Error> {
    LOOKING.put(ctx, &thread, &ctx.env().height);
    let taken = take(ctx, unread).await;
    LOOKING.remove(ctx, &thread);
    taken
}

// takes those of these paths whose file harness has no copy of, each file once
pub(crate) async fn ready(ctx: &Ctx, paths: impl IntoIterator<Item = String>) -> Result<(), Error> {
    let paths: Vec<String> = paths.into_iter().collect();
    let mut tried = BTreeSet::new();
    loop {
        let mut unread = unread(ctx, paths.iter().cloned())?;
        unread.retain(|one| tried.insert(one.clone()));
        if unread.is_empty() {
            return Ok(());
        }
        take(ctx, unread).await?;
    }
}

pub(crate) fn settings(
    ctx: &QueryCtx,
    agents: impl IntoIterator<Item = AccountNumber>,
) -> Result<Vec<String>, Error> {
    let mut paths = Vec::new();
    for number in agents {
        paths.extend(harnessed_agent(ctx, number)?.map(|agent| agent.path));
    }
    Ok(paths)
}

// what an op reads of the settings of the agent it names, or of a conversation's it names, taken
// before it does anything, so an update that cuts it off here leaves nothing half done
pub(crate) async fn before(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let of = |thread: &u64| -> Result<Option<AccountNumber>, Error> {
        Ok(lasting(ctx, *thread)?.map(|one| one.agent))
    };
    let agent = match op {
        Op::NewThread { agent }
        | Op::ForkThread { agent }
        | Op::OpenThread { agent, .. }
        | Op::OpenExternal { agent, .. }
        | Op::Tell { agent, .. }
        | Op::BindFor { account: agent, .. } => Some(*agent),
        Op::OpenWork { thread, .. }
        | Op::Bind { thread, .. }
        | Op::Hand { to: thread, .. }
        | Op::Renew { thread } => of(thread)?,
        _ => return Ok(()),
    };
    ready(ctx, settings(ctx, agent)?).await
}

pub(crate) fn before_asking(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    agent: &Agent,
    new_turn: bool,
) -> Result<(Vec<Unread>, Bound), Error> {
    let settings = unread(ctx, [agent.path.clone()])?;
    if !settings.is_empty() {
        return Ok((settings, Bound::default()));
    }
    crate::settings::keep(ctx, &agent.path)?;
    if !new_turn {
        return Ok((Vec::new(), Bound::default()));
    }
    let bound = match thread.last_input > thread.seen {
        true => {
            let again = crate::whole_turns::unknown(ctx, thread, agent)?;
            crate::room_rules::where_bound(ctx, thread, again)?
        }
        false => Bound::default(),
    };
    Ok((unread(ctx, bound.files())?, bound))
}
