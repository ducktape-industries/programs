//! The network's context every agent is told: the sections a files folder's context.toml names,
//! whole when a conversation starts or after a summary, and only what changed after that.
use ::program::{
    BlobId, Error, ExecCtx, Principal, QueryCtx, invalid, unauthorized, unexpected_reply,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::turns::continue_turn;
use crate::{Body, ThreadRow};

pub const NETWORK_CONTEXT: Map<String, ContextRoot> = Map::new("network-context/");
pub(crate) const CONTEXT_KEPT: Map<String, ContextTold> = Map::new("network-context-kept/");
pub(crate) const CONTEXT_TOLD: Map<u64, ContextTold> = Map::new("network-context-told/");
const NETWORK: &str = "network";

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
    NETWORK_CONTEXT.put(ctx, &NETWORK.to_owned(), &ContextRoot { root });
    Ok(())
}

pub(crate) fn by_the_vote_or_the_names_holder(ctx: &QueryCtx, what: &str) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let programs = env.role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs::Query::Owner(env.program.clone());
    let holder =
        match ctx.query::<::programs::Query, ::programs::Reply>(programs.clone(), &asked)? {
            ::programs::Reply::Owner { holder, .. } => holder,
            other => return Err(unexpected_reply(&programs, "Owner", &other)),
        };
    let account = env.sender.as_ref().and_then(Principal::account);
    match (account, holder) {
        (Some(account), Some(holder)) if holder.lists(account) => Ok(()),
        _ => Err(unauthorized(format!(
            "only the validators' vote or an account holding the name {} (programs Owner) {what}",
            env.program
        ))),
    }
}

pub(crate) fn tell(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let Some(now) = context_now(ctx)? else {
        return Ok(());
    };
    let told = CONTEXT_TOLD.get(ctx, &thread.id)?;
    let unchanged = told.as_ref().is_some_and(|told| told.tree == now.tree);
    if unchanged {
        return Ok(());
    }
    let text = match &told {
        None => Some(render::whole(&now, thread.agent)),
        Some(told) => render::changes(told, &now),
    };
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

fn context_now(ctx: &ExecCtx) -> Result<Option<ContextTold>, Error> {
    let network = NETWORK.to_owned();
    let Some(context) = NETWORK_CONTEXT.get(ctx, &network)? else {
        return Ok(None);
    };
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
