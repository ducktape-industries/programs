//! The files harness runs its agents by: settings and prompts, the network's context, a room's
//! rules, tool files. No block reads what a file holds, so a frame about to read some first `take`s
//! them, as a copy harness keeps by path until the file changes.
use std::collections::BTreeSet;

use ::program::{BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, all};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_contract::client::{self, Newest};
use identity_contract::AccountNumber;
use store::Map;

use crate::agents::{Agent, harnessed_agent};
use crate::state::{LOOKING, THREADS};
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
    at: Option<BlobId>,
) -> Result<(BlobId, Vec<u8>), Error> {
    let copy = COPIES.get(ctx, &path.to_owned())?;
    let named = client::file_at(ctx, path, at.as_ref())?;
    let (Some(copy), Some((snapshot, file))) = (copy, named) else {
        return client::read_here(ctx, path, at);
    };
    let is_of_it = copy.file == file;
    match copy.taken {
        Taken::Kept(body) if is_of_it || ctx.in_op() => match ctx.blob_get(body) {
            Some(kept) => Ok((snapshot, kept.body)),
            None => client::read_here(ctx, path, at),
        },
        Taken::Failed { code, why } if is_of_it => {
            client::read_here(ctx, path, at).map_err(|_| Error::new(code, why))
        }
        Taken::Kept(_) | Taken::Failed { .. } => client::read_here(ctx, path, at),
    }
}

// those of these paths whose file, as it is now, harness has no copy of
pub(crate) fn unread(
    ctx: &ExecCtx,
    paths: impl IntoIterator<Item = String>,
) -> Result<Vec<Unread>, Error> {
    let mut unread = Vec::new();
    for path in paths {
        let Ok(Some((_, file))) = client::file_at(ctx, &path, None) else {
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
    let newest = client::read_newest(ctx, path).await?;
    let path = path.to_owned();
    let line = COPIES.key(&path);
    let Some(Newest { file, bytes, .. }) = newest else {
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
        Ok(THREADS.get(ctx, thread)?.map(|row| row.agent))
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

// what a conversation's next request reads that harness has no copy of: its agent's settings first,
// as they name some of the rest
pub(crate) fn before_asking(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    agent: &Agent,
    new_turn: bool,
) -> Result<Vec<Unread>, Error> {
    let settings = unread(ctx, [agent.path.clone()])?;
    if !settings.is_empty() {
        return Ok(settings);
    }
    let mut paths = crate::agents::opens_with(ctx, &agent.path);
    paths.extend(crate::prompts::compaction_files(ctx, thread.agent)?);
    paths.extend(crate::tools::file::unlisted(ctx, agent.number));
    if new_turn {
        paths.extend(crate::network_context::untold(ctx)?);
    }
    unread(ctx, paths)
}
