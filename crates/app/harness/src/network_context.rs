//! The network's context every agent is told: the sections a files folder's context.toml names, as a
//! block of the system prompt that every conversation of an agent shares (`prepared.rs`).
use ::program::{BlobId, Error, ExecCtx, QueryCtx, invalid};
pub(crate) use harness_contract::ContextPiece;

pub(crate) use ::programs_role::by_the_vote_or_the_names_holder;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::agents::Agent;
use identity_role::AccountNumber;
use store::{Item, Map};
pub(crate) use written::written;

pub const NETWORK_CONTEXT: Map<String, ContextRoot> = Map::new("network-context/");
pub(crate) const CONTEXT_KEPT: Map<String, ContextTold> = Map::new("network-context-kept/");
pub(crate) const CONTEXT_READ: Item<ContextRead> = Item::new("network-context-read");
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

/// Which reading of the folder `CONTEXT_KEPT` holds, counted, and the agents whose entries it has.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextRead {
    pub root: String,
    pub tree: BlobId,
    pub reading: u64,
    pub agents: Vec<AccountNumber>,
}

/// The context as an agent is told it now: the reading its words are of, and the agents left out of it
/// as not active.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextStands {
    pub reading: u64,
    pub left_out: Vec<AccountNumber>,
}

pub(crate) fn set(ctx: &ExecCtx, root: String) -> Result<(), Error> {
    by_the_vote_or_the_names_holder(ctx, "names the network's context")?;
    let absolute = root.starts_with('/');
    if !absolute {
        return Err(invalid(
            "a network context's root is an absolute files path",
        ));
    }
    let root = root.trim_end_matches('/').to_owned();
    files_trait::stat(ctx, &root, None)?;
    moved(ctx, root);
    Ok(())
}

pub(crate) fn root(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    Ok(NETWORK_CONTEXT
        .get(ctx, &NETWORK.to_owned())?
        .map(|context| context.root))
}

pub(crate) fn manifest(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    Ok(root(ctx)?.map(|root| read::manifest(&root)))
}

pub(crate) fn moved(ctx: &ExecCtx, root: String) {
    NETWORK_CONTEXT.put(ctx, &NETWORK.to_owned(), &ContextRoot { root });
}

pub(crate) fn stands(ctx: &ExecCtx, agent: &Agent) -> Result<Option<ContextStands>, Error> {
    if goes_without(ctx, agent)? {
        return Ok(None);
    }
    let is_kept = match changed(ctx)? {
        Some((root, tree)) => read_anew(ctx, root, tree)?.is_kept,
        None => true,
    };
    let Some(read) = CONTEXT_READ.get(ctx)?.filter(|_| is_kept) else {
        return Ok(None);
    };
    let mut left_out = Vec::new();
    for agent in read.agents {
        if read::is_not_active(ctx, agent)? {
            left_out.push(agent);
        }
    }
    Ok(Some(ContextStands {
        reading: read.reading,
        left_out,
    }))
}

pub(crate) fn words(ctx: &ExecCtx, agent: &Agent) -> Result<Option<String>, Error> {
    if goes_without(ctx, agent)? {
        return Ok(None);
    }
    let read = match changed(ctx)? {
        Some((root, tree)) => Some(read_anew(ctx, root, tree)?.now),
        None => CONTEXT_KEPT.get(ctx, &NETWORK.to_owned())?,
    };
    let Some(read) = read else {
        return Ok(None);
    };
    let now = read::active_agents_only(ctx, read)?;
    Ok(words_of(ctx, &now, agent))
}

pub(crate) fn words_of(ctx: &QueryCtx, context: &ContextTold, agent: &Agent) -> Option<String> {
    let starts_light = crate::agents::light(ctx, &agent.path).is_some();
    words::of(context, (!starts_light).then_some(agent.number))
}

pub(crate) fn manifest_reads(ctx: &QueryCtx, path: &str, text: &str) -> Result<(), Error> {
    let Some(root) = root(ctx)? else {
        return Ok(());
    };
    if path != format!("{root}/{MANIFEST}") {
        return Ok(());
    }
    read::parse(text)
        .and_then(|_| read::untold(text))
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
    let still_kept = CONTEXT_READ
        .get(ctx)?
        .is_some_and(|kept| kept.tree == tree && kept.root == root);
    Ok((!still_kept).then_some((root, tree)))
}

// the files read before the agent is told: those of a changed context, and for one that starts light
// its context.toml, which says whether the agent is told at all
pub(crate) fn untold(ctx: &QueryCtx, agent: &Agent) -> Result<Vec<String>, Error> {
    let told = match goes_without(ctx, agent)? {
        true => None,
        false => changed(ctx)?,
    };
    if let Some((root, _)) = told {
        return read::files(ctx, &root);
    }
    let asks_first = crate::agents::light(ctx, &agent.path).is_some();
    let root = root(ctx)?.filter(|_| asks_first);
    Ok(root.map(|root| read::manifest(&root)).into_iter().collect())
}

/// Whether the agent starts light and the context names it among those that go without it.
pub(crate) fn goes_without(ctx: &QueryCtx, agent: &Agent) -> Result<bool, Error> {
    let starts_light = crate::agents::light(ctx, &agent.path).is_some();
    match root(ctx)?.filter(|_| starts_light) {
        Some(root) => read::leaves_out(ctx, &root, agent.number),
        None => Ok(false),
    }
}

struct Reading {
    now: ContextTold,
    is_kept: bool,
}

fn read_anew(ctx: &ExecCtx, root: String, tree: BlobId) -> Result<Reading, Error> {
    let now = read::context(ctx, &root, tree)?;
    let is_kept = crate::copies::unread(ctx, read::files(ctx, &root)?)?.is_empty();
    if is_kept {
        let before = CONTEXT_READ.get(ctx)?.map_or(0, |read| read.reading);
        let read = ContextRead {
            root,
            tree,
            reading: before + 1,
            agents: read::agents(&now),
        };
        CONTEXT_READ.put(ctx, &read);
        CONTEXT_KEPT.put(ctx, &NETWORK.to_owned(), &now);
    }
    Ok(Reading { now, is_kept })
}

mod read;
#[cfg(test)]
mod tests;
mod words;
mod written;
