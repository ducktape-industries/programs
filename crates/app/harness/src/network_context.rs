//! The network's context every agent is told: the sections a files folder's context.toml names,
//! whole when a conversation starts or after a summary, and only what changed after that.
use ::program::{BlobId, Error, ExecCtx, Principal, QueryCtx, invalid};
pub(crate) use ::programs::by_the_vote_or_the_names_holder;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::turns::continue_turn;
use crate::{Body, ThreadRow};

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

/// One section's text, or one agent's entry in a section of entries (its key the agent's number).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextPiece {
    pub section: String,
    pub key: String,
    pub text: String,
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
    if let Some(reason) = crate::prompts::left_out(ctx, &root)? {
        return Err(invalid(format!("{root} is {reason}")));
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
    let refresh = crate::prompts::context_refresh(ctx, thread.id)?;
    let unchanged = told.as_ref() == Some(&now);
    let nothing_to_tell = unchanged && refresh.is_none();
    if nothing_to_tell {
        return Ok(());
    }
    let text = match (&told, refresh) {
        (Some(told), None) => render::changes(told, &now),
        (None, _) | (Some(_), Some(_)) => Some(render::whole(&now, thread.agent)),
    };
    if let Some(revision) = refresh {
        crate::prompts::context_refreshed(ctx, thread.id, revision);
    }
    CONTEXT_TOLD.put(ctx, &thread.id, &now);
    let Some(text) = text else {
        return Ok(());
    };
    let body = Body::Post {
        author: Principal::Root,
        text,
    };
    continue_turn(ctx, thread, body, Vec::new())
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) {
    CONTEXT_TOLD.remove(ctx, &thread);
}

pub(crate) fn revised_by_a_person(ctx: &QueryCtx, root: &str, path: &str) -> Result<bool, Error> {
    if path == format!("{root}/{MANIFEST}") {
        return Ok(true);
    }
    let Ok(sections) = read::sections(ctx, root)? else {
        return Ok(false);
    };
    Ok(sections
        .iter()
        .any(|section| section.person_only && section.holds(root, path)))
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

fn context_now(ctx: &ExecCtx) -> Result<Option<ContextTold>, Error> {
    let network = NETWORK.to_owned();
    let Some(context) = NETWORK_CONTEXT.get(ctx, &network)? else {
        return Ok(None);
    };
    if crate::prompts::left_out(ctx, &context.root)?.is_some() {
        return Ok(None);
    }
    let kept = CONTEXT_KEPT.get(ctx, &network)?;
    let Some(tree) = read::tree(ctx, &context.root)? else {
        return Ok(kept);
    };
    let still_kept = kept
        .as_ref()
        .is_some_and(|kept| kept.tree == tree && kept.root == context.root);
    if still_kept {
        return Ok(kept);
    }
    let now = read::context(ctx, &context.root, tree)?;
    CONTEXT_KEPT.put(ctx, &network, &now);
    Ok(Some(now))
}

mod read;
mod render;
#[cfg(test)]
mod tests;
