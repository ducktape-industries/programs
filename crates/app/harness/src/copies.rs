//! The files harness's blocks read for its agents: settings and prompts, the network's context, a
//! room's rules, tool files. A storage may have one's bytes in the members' place, where no block
//! reads them: a frame about to read some first `take`s them, as a copy harness keeps by path.
use ::program::{BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, all};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_contract::client;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unread {
    pub path: String,
    pub file: BlobId,
    snapshot: BlobId,
}

fn copy_of(ctx: &QueryCtx, path: &str, file: BlobId) -> Result<Option<Taken>, Error> {
    let copy = COPIES.get(ctx, &path.to_owned())?;
    Ok(copy.filter(|copy| copy.file == file).map(|copy| copy.taken))
}

// a path's bytes and the snapshot they are of: harness's copy, where it keeps one of the file the
// path names, else as files answers here
pub(crate) fn read(
    ctx: &QueryCtx,
    path: &str,
    at: Option<BlobId>,
) -> Result<(BlobId, Vec<u8>), Error> {
    if !COPIES.has(ctx, &path.to_owned()) {
        return client::read_here(ctx, path, at);
    }
    let Some((snapshot, file)) = client::file_at(ctx, path, at.as_ref())? else {
        return client::read_here(ctx, path, at);
    };
    match copy_of(ctx, path, file)? {
        Some(Taken::Kept(body)) => match ctx.blob_get(body) {
            Some(kept) => Ok((snapshot, kept.body)),
            None => client::read_here(ctx, path, at),
        },
        Some(Taken::Failed { code, why }) => {
            client::read_here(ctx, path, at).map_err(|_| Error::new(code, why))
        }
        None => client::read_here(ctx, path, at),
    }
}

// those of these paths this block can't read
pub(crate) fn unread(
    ctx: &ExecCtx,
    paths: impl IntoIterator<Item = String>,
) -> Result<Vec<Unread>, Error> {
    let mut unread = Vec::new();
    for path in paths {
        let Ok(Some((snapshot, file))) = client::file_at(ctx, &path, None) else {
            continue;
        };
        let copied = matches!(copy_of(ctx, &path, file)?, Some(Taken::Kept(_)));
        let read = copied || client::is_readable(ctx, file)?;
        if !read {
            unread.push(Unread {
                path,
                snapshot,
                file,
            });
        }
    }
    Ok(unread)
}

// reads each outside the block and keeps its copy, or why it did not read
pub(crate) async fn take(ctx: &Ctx, unread: Vec<Unread>) -> Result<(), Error> {
    let reads = unread
        .iter()
        .map(|one| client::read_outside(ctx, &one.path, one.snapshot, one.file));
    let bodies = all(reads).await;
    for (one, body) in unread.into_iter().zip(bodies) {
        let line = COPIES.key(&one.path);
        let taken = match body {
            Ok(bytes) => Taken::Kept(ctx.blob_put_on(HashKind::Sha256, KIND, bytes, line)?),
            Err(error) => {
                ctx.blob_release_lines(line);
                Taken::Failed {
                    code: error.code.to_string(),
                    why: error.message,
                }
            }
        };
        let copy = Copy {
            file: one.file,
            taken,
        };
        COPIES.put(ctx, &one.path, &copy);
    }
    Ok(())
}

// takes what a conversation's next request reads; another frame of the conversation waits on it
pub(crate) async fn take_for(ctx: &Ctx, thread: u64, unread: Vec<Unread>) -> Result<(), Error> {
    LOOKING.put(ctx, &thread, &ctx.env().height);
    let taken = take(ctx, unread).await;
    LOOKING.remove(ctx, &thread);
    taken
}

// takes those of these paths this block can't read
pub(crate) async fn ready(ctx: &Ctx, paths: impl IntoIterator<Item = String>) -> Result<(), Error> {
    let unread = unread(ctx, paths)?;
    match unread.is_empty() {
        true => Ok(()),
        false => take(ctx, unread).await,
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

// what a message heard in a room reads before its turn: the settings of the agents that may hear
// it and the room's rules, which the hearing itself refuses where they can't be asked
pub(crate) async fn before_hearing(
    ctx: &Ctx,
    agents: impl IntoIterator<Item = AccountNumber>,
    room: Option<&str>,
) -> Result<(), Error> {
    let mut paths = settings(ctx, agents)?;
    if let Some(room) = room {
        paths.extend(crate::room_rules::file(ctx, room).ok().flatten());
    }
    ready(ctx, paths).await
}

// what an op reads of the settings of the agent it names, or of a conversation's it names
pub(crate) async fn before(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let of = |thread: &u64| -> Result<Option<AccountNumber>, Error> {
        Ok(THREADS.get(ctx, thread)?.map(|row| row.agent))
    };
    let agent = match op {
        Op::Attributed(change) => {
            let room = crate::agents::message_channel(ctx, change);
            let room = room.ok().flatten();
            return before_hearing(ctx, [change.recipient], room.as_deref()).await;
        }
        Op::NewThread { agent }
        | Op::ForkThread { agent }
        | Op::OpenThread { agent, .. }
        | Op::OpenExternal { agent, .. }
        | Op::Give { agent, .. }
        | Op::Tell { agent, .. }
        | Op::BindFor { account: agent, .. } => Some(*agent),
        Op::OpenWork { thread, .. }
        | Op::Bind { thread, .. }
        | Op::Hand { to: thread, .. }
        | Op::Renew { thread }
        | Op::Rested { thread } => of(thread)?,
        _ => return Ok(()),
    };
    ready(ctx, settings(ctx, agent)?).await
}

// what a conversation's next request reads that this block can't: its agent's settings first, as
// they name some of the rest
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
