//! Change endpoints remain fixed after closing or merging, independently of refs.

use ::program::{Error, QueryCtx};
use gitcore::{Hash, Oid};

use crate::contract::{Change, ChangeState, Revision};
use crate::state::{
    CLOSED_HEADS, ChangeHeads, INITIAL_REF_TARGETS, load_ref, load_repo, ref_key, repo_hash,
    storage,
};

pub(crate) fn load(ctx: &QueryCtx, repo: &str, change: &Change) -> Result<ChangeHeads, Error> {
    if let Some(heads) = &change.merged_heads {
        let source = change
            .merge_oid
            .clone()
            .unwrap_or_else(|| heads.source.clone());
        return Ok((Some(source), Some(heads.target.clone())));
    }
    let saved = match change.state {
        ChangeState::Closed => CLOSED_HEADS.get(ctx, &(repo.to_owned(), change.n))?,
        _ => None,
    };
    if let Some(heads) = saved {
        return Ok(heads);
    }
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let source = match &change.from {
        Revision::Ref(name) => reference(ctx, repo, name, hash, change.state)?,
        Revision::Oid(oid) => Some(oid.clone()),
    };
    let target = reference(ctx, repo, &change.into, hash, change.state)?;
    Ok((source, target))
}

fn reference(
    ctx: &QueryCtx,
    repo: &str,
    name: &[u8],
    hash: Hash,
    state: ChangeState,
) -> Result<Option<String>, Error> {
    let saved = match state {
        ChangeState::Closed => INITIAL_REF_TARGETS.get(ctx, &ref_key(repo, name))?,
        _ => None,
    };
    if let Some(initial) = saved {
        return initial
            .map(|bytes| {
                Oid::from_bytes(hash, &bytes)
                    .map(|oid| oid.to_hex())
                    .map_err(|error| storage(error.to_string()))
            })
            .transpose();
    }
    Ok(load_ref(ctx, repo, name, hash)?.map(|oid| oid.to_hex()))
}
