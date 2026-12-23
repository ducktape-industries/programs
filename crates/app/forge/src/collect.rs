//! Collection of the objects no root reaches, worked out off chain: a deleted ref counts in
//! `UNREACHED`, a node forge is placed on opens a collection and walks the roots itself (`halo`),
//! and forge lets go of what it found, refusing a page read before an object was named again.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use gitcore::{Commit, Hash, Kind, Objects, Oid, Tag, Tree};

use crate::objects::{ObjectStore, blob_id_of, oid_of};
use crate::state::{
    NAMED, NEWEST_NAMED, OBJECTS, PLACES, STAGED, STAGED_BY, STAGED_IN, UNREACHED, load_bounds,
    place_of, storage,
};
use crate::{
    Change, ChangeState, Collecting, HeldCommit, Principal, Review, Revision, Unreached,
    UnreachedStep,
};

const RETIRED_KEYS: [&str; 3] = ["collection", "collect-again", "collect-swept"];

pub(crate) fn change_roots(change: &Change) -> Vec<Oid> {
    let roots: Vec<&str> = match change.state {
        ChangeState::Open => match &change.from {
            Revision::Oid(hex) => vec![hex.as_str()],
            Revision::Ref(_) => Vec::new(),
        },
        ChangeState::Merged => match (&change.merge_oid, &change.merged_heads) {
            (Some(merged), _) => vec![merged.as_str()],
            (None, Some(heads)) => vec![heads.source.as_str(), heads.target.as_str()],
            (None, None) => Vec::new(),
        },
        ChangeState::Closed => Vec::new(),
    };
    roots.into_iter().filter_map(oid_from_hex).collect()
}

pub(crate) fn review_roots(review: &Review) -> Vec<Oid> {
    std::iter::once(review.draft.commit_oid.as_str())
        .chain(review.draft.base_oid.as_deref())
        .filter_map(oid_from_hex)
        .collect()
}

pub(crate) fn hex_roots<'a>(hexes: impl IntoIterator<Item = &'a Option<String>>) -> Vec<Oid> {
    hexes
        .into_iter()
        .filter_map(|hex| hex.as_deref())
        .filter_map(oid_from_hex)
        .collect()
}

pub(crate) fn root_gone(ctx: &ExecCtx) -> Result<(), Error> {
    UNREACHED.update(ctx, |unreached| unreached.gone += 1)?;
    Ok(())
}

pub(crate) fn reached(ctx: &ExecCtx, oids: &[Oid]) -> Result<(), Error> {
    let open = UNREACHED
        .get(ctx)?
        .is_some_and(|unreached| unreached.open.is_some());
    if !open || oids.is_empty() {
        return Ok(());
    }
    let height = ctx.env().height;
    for oid in oids {
        NAMED.insert(ctx, &(height, oid.as_bytes().to_vec()));
    }
    NEWEST_NAMED.put(ctx, &height);
    Ok(())
}

pub(crate) fn reached_bytes(ctx: &ExecCtx, bytes: &[Option<&[u8]>]) -> Result<(), Error> {
    let oids: Vec<Oid> = bytes.iter().flatten().filter_map(|b| oid_from(b)).collect();
    reached(ctx, &oids)
}

type Stage = (Vec<u8>, Principal, String);

pub(crate) fn staged(ctx: &ExecCtx, by: &Principal, repo: &str, oids: &[Oid]) {
    for oid in oids {
        let oid = oid.as_bytes().to_vec();
        STAGED_IN.insert(ctx, &(by.clone(), repo.to_owned(), oid.clone()));
        STAGED_BY.insert(ctx, &(oid, by.clone(), repo.to_owned()));
    }
}

fn dropped(ctx: &ExecCtx, stage: Stage) {
    STAGED_BY.remove(ctx, &stage);
    let (oid, by, repo) = stage;
    STAGED_IN.remove(ctx, &(by, repo, oid));
}

pub(crate) fn given_up(ctx: &ExecCtx, by: &Principal, repo: String) -> Result<bool, Error> {
    let bound = load_bounds(ctx)?.push_walk;
    let theirs = STAGED_IN.prefix_of(&(by.clone(), repo)).limit(bound);
    let stages = STAGED_IN.scan(ctx, theirs)?;
    let more = stages.len() as u64 == bound;
    if stages.is_empty() {
        return Ok(false);
    }
    for (by, repo, oid) in stages {
        dropped(ctx, (oid, by, repo));
    }
    root_gone(ctx)?;
    Ok(more)
}

pub(crate) fn bounded(ctx: &QueryCtx, limit: u64) -> Result<u64, Error> {
    if limit == 0 {
        return Err(invalid("limit is at least 1"));
    }
    Ok(limit.min(load_bounds(ctx)?.push_walk))
}

pub(crate) fn unreached(ctx: &ExecCtx, step: UnreachedStep) -> Result<(), Error> {
    placed_node(ctx)?;
    let mut state = UNREACHED.get(ctx)?.unwrap_or_default();
    match step {
        UnreachedStep::Open => opened(ctx, &mut state)?,
        UnreachedStep::Let {
            base,
            read,
            oids,
            unstaged,
        } => {
            current(ctx, &state, base, read)?;
            let_go(ctx, &mut state, &oids, &unstaged)?;
        }
        UnreachedStep::Close { base, read } => {
            current(ctx, &state, base, read)?;
            closed(ctx, &mut state)?;
        }
    }
    UNREACHED.put(ctx, &state);
    ctx.set_return_data(abi::encode(&state));
    Ok(())
}

fn placed_node(ctx: &ExecCtx) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let placed_by = halo_queue::placed_on(ctx, &node)?.map(|placement| placement.by);
    let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let vote = identity_contract::account_of(ctx, &validators)?;
    let chain_places = halo_queue::chain_places(ctx, &node)?;
    if chosen_by_vote(placed_by, vote, chain_places) {
        return Ok(());
    }
    Err(unauthorized(format!(
        "node {} holds no placement of forge the validators' vote made and still rules: only a node the vote placed forge on, and can still unplace it from, judges what no root reaches",
        abi::hex(&node)
    )))
}

pub(crate) fn chosen_by_vote(
    placed_by: Option<u64>,
    vote: Option<u64>,
    chain_places: bool,
) -> bool {
    chain_places && matches!((placed_by, vote), (Some(by), Some(vote)) if by == vote)
}

fn opened(ctx: &ExecCtx, state: &mut Unreached) -> Result<(), Error> {
    if let Some(open) = &state.open {
        return Err(wrong_state(format!(
            "the collection opened at {} is open still: Close it first",
            open.at
        )));
    }
    if state.gone == state.done {
        return Err(wrong_state("no root went since the last collection"));
    }
    for key in RETIRED_KEYS {
        ctx.delete(key.as_bytes().to_vec());
    }
    state.open = Some(Collecting {
        at: ctx.env().height,
        gone: state.gone,
    });
    Ok(())
}

fn current(ctx: &ExecCtx, state: &Unreached, base: u64, read: u64) -> Result<(), Error> {
    let Some(open) = &state.open else {
        return Err(wrong_state("no collection is open"));
    };
    if open.at != base {
        return Err(wrong_state(format!(
            "the open collection began at {}, not at {base}",
            open.at
        )));
    }
    if read < base || read > ctx.env().height {
        return Err(invalid(format!(
            "read {read} is not between the collection's base {base} and this block"
        )));
    }
    let newest = NEWEST_NAMED.get(ctx)?.unwrap_or(0);
    if newest > read {
        return Err(wrong_state(format!(
            "an object was named at {newest}, after this page was read at {read}"
        )));
    }
    Ok(())
}

fn let_go(
    ctx: &ExecCtx,
    state: &mut Unreached,
    oids: &[Vec<u8>],
    unstaged: &[Vec<u8>],
) -> Result<(), Error> {
    let bound = load_bounds(ctx)?.push_walk;
    let asked = (oids.len() + unstaged.len()) as u64;
    if asked > bound {
        return Err(invalid(format!(
            "a page lets go of at most {bound} objects and stages, not {asked}"
        )));
    }
    for bytes in oids {
        if !OBJECTS.has(ctx, bytes) {
            continue;
        }
        OBJECTS.remove(ctx, bytes);
        let Some(id) = oid_from(bytes).map(|oid| blob_id_of(&oid)) else {
            continue;
        };
        let Some(header) = ctx.blob_stat(id) else {
            continue;
        };
        if Kind::parse(header.kind.as_bytes()).is_err() {
            continue;
        }
        ctx.blob_release(id);
        state.released += 1;
        state.released_bytes += header.len;
    }
    for bytes in unstaged {
        STAGED.remove(ctx, bytes);
        let theirs = STAGED_BY.prefix_of(bytes).limit(bound);
        for stage in STAGED_BY.scan(ctx, theirs)? {
            dropped(ctx, stage);
        }
    }
    Ok(())
}

fn closed(ctx: &ExecCtx, state: &mut Unreached) -> Result<(), Error> {
    let bound = load_bounds(ctx)?.push_walk;
    let page = NAMED.batch(ctx, None, bound)?;
    for (named, ()) in &page.rows {
        NAMED.remove(ctx, named);
    }
    if page.next.is_some() {
        return Ok(());
    }
    if let Some(open) = state.open.take() {
        state.done = open.gone;
    }
    Ok(())
}

pub(crate) fn reaches(ctx: &QueryCtx, oids: &[Vec<u8>]) -> Result<Vec<Vec<Vec<u8>>>, Error> {
    let bound = load_bounds(ctx)?.push_walk;
    if oids.len() as u64 > bound {
        return Err(invalid(format!(
            "Reaches reads at most {bound} objects, not {}",
            oids.len()
        )));
    }
    let store = ObjectStore::new(ctx);
    oids.iter()
        .map(|bytes| {
            let Some(oid) = oid_from(bytes) else {
                return Ok(Vec::new());
            };
            let found = children(ctx, &store, &oid)?;
            Ok(found
                .iter()
                .map(|child| child.as_bytes().to_vec())
                .collect())
        })
        .collect()
}

pub(crate) fn commits(
    ctx: &QueryCtx,
    packed: bool,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<(Vec<HeldCommit>, Option<Vec<u8>>), Error> {
    let limit = bounded(ctx, limit)?;
    let (oids, next) = if packed {
        let page = PLACES.batch(ctx, after, limit)?;
        let oids: Vec<Vec<u8>> = page.rows.into_iter().map(|(oid, _)| oid).collect();
        (oids, page.next)
    } else {
        let page = OBJECTS.batch(ctx, after, limit)?;
        let oids: Vec<Vec<u8>> = page.rows.into_iter().map(|(oid, ())| oid).collect();
        (oids, page.next)
    };
    let store = ObjectStore::new(ctx);
    let mut commits = Vec::new();
    for oid in oids.iter().filter_map(|bytes| oid_from(bytes)) {
        if let Some(commit) = held_commit(&store, &oid)? {
            commits.push(commit);
        }
    }
    Ok((commits, next))
}

fn held_commit(store: &ObjectStore, oid: &Oid) -> Result<Option<HeldCommit>, Error> {
    let unread = |error: gitcore::Error| storage(format!("object {oid}: {error}"));
    let header = store.header(oid).map_err(unread)?;
    if !matches!(Kind::parse(header.kind.as_bytes()), Ok(Kind::Commit)) {
        return Ok(None);
    }
    let Some(object) = store.get(oid).map_err(unread)? else {
        return Err(storage(format!(
            "object {oid} is forge's, but this node read none of it"
        )));
    };
    let commit = Commit::parse(&object.body, oid.hash()).map_err(unread)?;
    let summary = commit
        .message
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    let name = String::from_utf8_lossy(&commit.author.name);
    let email = String::from_utf8_lossy(&commit.author.email);
    Ok(Some(HeldCommit {
        oid: oid.to_hex(),
        parents: commit.parents.iter().map(Oid::to_hex).collect(),
        author: format!("{name} <{email}>"),
        time: commit.author.time,
        summary: String::from_utf8_lossy(summary).into_owned(),
    }))
}

fn children(ctx: &QueryCtx, store: &ObjectStore, oid: &Oid) -> Result<Vec<Oid>, Error> {
    let place = place_of(ctx, oid)?;
    let held = place.is_some() || OBJECTS.has(ctx, &oid.as_bytes().to_vec());
    let base = place.and_then(|place| place.base).map(|base| oid_of(&base));
    let Ok(header) = store.header(oid) else {
        if held {
            return Err(storage(format!(
                "object {oid} is forge's, but this node read none of it: no walk reads it as a leaf"
            )));
        }
        return Ok(Vec::new());
    };
    let Ok(kind) = Kind::parse(header.kind.as_bytes()) else {
        return Ok(Vec::new());
    };
    let hash = oid.hash();
    let unread = |error: gitcore::Error| storage(format!("object {oid}: {error}"));
    let body = || -> Result<Vec<u8>, Error> {
        let object = store.get(oid).map_err(unread)?;
        Ok(object.map(|object| object.body).unwrap_or_default())
    };
    let mut found = match kind {
        Kind::Blob => Vec::new(),
        Kind::Commit => {
            let commit = Commit::parse(&body()?, hash).map_err(unread)?;
            std::iter::once(commit.tree).chain(commit.parents).collect()
        }
        Kind::Tree => {
            let tree = Tree::parse(&body()?, hash).map_err(unread)?;
            tree.entries.into_iter().map(|entry| entry.id).collect()
        }
        Kind::Tag => vec![Tag::parse(&body()?, hash).map_err(unread)?.object],
    };
    found.extend(base);
    Ok(found)
}

pub(crate) fn oid_from(bytes: &[u8]) -> Option<Oid> {
    let hash = match bytes.len() {
        20 => Hash::Sha1,
        32 => Hash::Sha256,
        _ => return None,
    };
    Oid::from_bytes(hash, bytes).ok()
}

pub(crate) fn oid_from_hex(hex: &str) -> Option<Oid> {
    let hash = match hex.len() {
        40 => Hash::Sha1,
        64 => Hash::Sha256,
        _ => return None,
    };
    Oid::from_hex(hash, hex.as_bytes()).ok()
}

#[cfg(test)]
mod tests;
