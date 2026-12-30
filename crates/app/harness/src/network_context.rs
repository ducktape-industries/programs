//! The network's context every agent is told: the sections a files folder's context.toml names,
//! whole when a conversation starts or after a summary, and only what changed after that.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, invalid};
pub(crate) use harness_contract::ContextPiece;

pub(crate) use ::programs_contract::by_the_vote_or_the_names_holder;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::agents::Agent;
use crate::turns::goes_with_the_request;
use crate::{Body, ThreadRow};
use identity_contract::AccountNumber;
use store::{Item, Map};
pub(crate) use written::written;

pub const NETWORK_CONTEXT: Map<String, ContextRoot> = Map::new("network-context/");
pub(crate) const CONTEXT_KEPT: Map<String, ContextTold> = Map::new("network-context-kept/");
pub(crate) const CONTEXT_TOLD: Map<u64, ContextTold> = Map::new("network-context-told/");
pub(crate) const CONTEXT_READ: Item<ContextRead> = Item::new("network-context-read");
pub(crate) const CONTEXT_TOLD_AT: Map<u64, ContextToldAt> = Map::new("network-context-told-at/");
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

/// The reading a conversation was last told of, and the agents left out of it as not active.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextToldAt {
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

pub(crate) fn tell(ctx: &ExecCtx, thread: &mut ThreadRow, agent: &Agent) -> Result<(), Error> {
    let told_at = CONTEXT_TOLD_AT.get(ctx, &thread.id)?;
    let told_it_all = standing(ctx)?.is_some_and(|stands| told_at == Some(stands));
    let nothing_to_tell = told_it_all || goes_without(ctx, agent)?;
    if nothing_to_tell {
        return Ok(());
    }
    let Some(read) = context_now(ctx)? else {
        return Ok(());
    };
    match standing(ctx)? {
        Some(reads) => CONTEXT_TOLD_AT.put(ctx, &thread.id, &reads),
        None => CONTEXT_TOLD_AT.remove(ctx, &thread.id),
    }
    let now = read::active_agents_only(ctx, read)?;
    let told = CONTEXT_TOLD.get(ctx, &thread.id)?;
    if told.as_ref() == Some(&now) {
        return Ok(());
    }
    let notice = match &told {
        Some(told) => notices::changes(told, &now),
        None => {
            let starts_light = crate::agents::light(ctx, &agent.path).is_some();
            notices::whole(&now, (!starts_light).then_some(agent.number))
        }
    };
    CONTEXT_TOLD.put(ctx, &thread.id, &now);
    let Some(notice) = notice else {
        return Ok(());
    };
    goes_with_the_request(ctx, thread, Body::Harness { notice })
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) {
    CONTEXT_TOLD.remove(ctx, &thread);
    CONTEXT_TOLD_AT.remove(ctx, &thread);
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

// what a conversation told now is told of; none while harness keeps no reading of the folder as it is
fn standing(ctx: &QueryCtx) -> Result<Option<ContextToldAt>, Error> {
    let Some(read) = CONTEXT_READ.get(ctx)? else {
        return Ok(None);
    };
    let is_current = root(ctx)?.is_some() && changed(ctx)?.is_none();
    if !is_current {
        return Ok(None);
    }
    let mut left_out = Vec::new();
    for agent in read.agents {
        if read::is_not_active(ctx, agent)? {
            left_out.push(agent);
        }
    }
    Ok(Some(ContextToldAt {
        reading: read.reading,
        left_out,
    }))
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
        let before = CONTEXT_READ.get(ctx)?.map_or(0, |read| read.reading);
        let read = ContextRead {
            root,
            tree,
            reading: before + 1,
            agents: read::agents(&now),
        };
        CONTEXT_READ.put(ctx, &read);
        CONTEXT_KEPT.put(ctx, &network, &now);
    }
    Ok(Some(now))
}

mod notices;
mod read;
#[cfg(test)]
mod tests;
mod written;
