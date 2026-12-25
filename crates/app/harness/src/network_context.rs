//! The network's context every agent is told: the sections a files folder's context.toml names,
//! whole when a conversation starts or after a summary, and only what changed after that.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, invalid};
pub(crate) use harness_contract::ContextPiece;

pub(crate) use ::programs_contract::by_the_vote_or_the_names_holder;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::turns::continue_turn;
use crate::{Body, ThreadRow};
use store::Map;

pub const NETWORK_CONTEXT: Map<String, ContextRoot> = Map::new("network-context/");
pub(crate) const CONTEXT_KEPT: Map<String, ContextTold> = Map::new("network-context-kept/");
pub(crate) const CONTEXT_TOLD: Map<u64, ContextTold> = Map::new("network-context-told/");
const NETWORK: &str = "network";
const MANIFEST: &str = "context.toml";

/// The files folder the network's context is read from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextRoot {
    pub root: String,
}

/// The context as read at one tree of its folder: its pieces, and the sections of entries with
/// the folder each agent writes its own entry in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextTold {
    pub root: String,
    pub tree: BlobId,
    pub pieces: Vec<ContextPiece>,
    pub entry_folders: Vec<(String, String)>,
}

pub(crate) fn set(ctx: &ExecCtx, root: String) -> Result<(), Error> {
    by_the_vote_or_the_names_holder(ctx, "names the network's context")?;
    let absolute = root.starts_with('/');
    if !absolute {
        return Err(invalid(
            "a network context's root is an absolute files path",
        ));
    }
    moved(ctx, root);
    Ok(())
}

pub(crate) fn root(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    Ok(NETWORK_CONTEXT
        .get(ctx, &NETWORK.to_owned())?
        .map(|context| context.root))
}

pub(crate) fn moved(ctx: &ExecCtx, root: String) {
    NETWORK_CONTEXT.put(ctx, &NETWORK.to_owned(), &ContextRoot { root });
}

pub(crate) fn tell(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let Some(read) = context_now(ctx)? else {
        return Ok(());
    };
    let now = read::active_agents_only(ctx, read)?;
    let told = CONTEXT_TOLD.get(ctx, &thread.id)?;
    if told.as_ref() == Some(&now) {
        return Ok(());
    }
    let notice = match &told {
        Some(told) => notices::changes(told, &now),
        None => Some(notices::whole(&now, thread.agent)),
    };
    CONTEXT_TOLD.put(ctx, &thread.id, &now);
    let Some(notice) = notice else {
        return Ok(());
    };
    continue_turn(ctx, thread, Body::Harness { notice }, Vec::new())
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) {
    CONTEXT_TOLD.remove(ctx, &thread);
}

pub(crate) fn manifest_reads(ctx: &QueryCtx, path: &str, text: &str) -> Result<(), Error> {
    let Some(root) = root(ctx)? else {
        return Ok(());
    };
    if path != format!("{root}/{MANIFEST}") {
        return Ok(());
    }
    read::parse(text)
        .map(|_| ())
        .map_err(|malformed| invalid(format!("write: the new text does not parse: {malformed}")))
}

// the context's root and its folder's tree, where harness keeps no reading of that tree
fn changed(ctx: &QueryCtx) -> Result<Option<(String, BlobId)>, Error> {
    let Some(root) = root(ctx)? else {
        return Ok(None);
    };
    let Some(tree) = read::tree(ctx, &root)? else {
        return Ok(None);
    };
    let still_kept = CONTEXT_KEPT
        .get(ctx, &NETWORK.to_owned())?
        .is_some_and(|kept| kept.tree == tree && kept.root == root);
    Ok((!still_kept).then_some((root, tree)))
}

// the files a changed context is read from
pub(crate) fn untold(ctx: &QueryCtx) -> Result<Vec<String>, Error> {
    match changed(ctx)? {
        Some((root, _)) => read::files(ctx, &root),
        None => Ok(Vec::new()),
    }
}

fn context_now(ctx: &ExecCtx) -> Result<Option<ContextTold>, Error> {
    if root(ctx)?.is_none() {
        return Ok(None);
    }
    let network = NETWORK.to_owned();
    let Some((root, tree)) = changed(ctx)? else {
        return CONTEXT_KEPT.get(ctx, &network);
    };
    let now = read::context(ctx, &root, tree)?;
    let read_whole = crate::copies::unread(ctx, read::files(ctx, &root)?)?.is_empty();
    if read_whole {
        CONTEXT_KEPT.put(ctx, &network, &now);
    }
    Ok(Some(now))
}

mod notices;
mod read;
#[cfg(test)]
mod tests;
