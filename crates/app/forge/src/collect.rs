//! Collection of the objects no root reaches: a deleted ref counts in `ROOTS_GONE`, a node forge is
//! placed on walks what is not settled off chain (`halo`, `unsettled`), and forge lets go of what it
//! found there, refusing a page with an object named after it was read.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use gitcore::{Commit, Hash, Kind, Link, Objects, Oid};

use crate::objects::{Held, ObjectStore, blob_id_of, names_of, oid_of, row_of};
use crate::state::{
    LINKS, MADE_FROM, OBJECTS, PLACES, ROOTS_GONE, STAGED, STAGED_BY, STAGED_IN, UNREACHED,
    UNSETTLED, load_bounds, storage,
};
use crate::{
    Change, ChangeState, Collecting, HeldCommit, Principal, Review, Revision, Unreached,
    UnreachedStep,
};

pub(crate) const LET_A_RUN: u64 = 1_500;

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

pub(crate) fn root_gone(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    let repo = repo.to_owned();
    let gone = ROOTS_GONE.get(ctx, &repo)?.unwrap_or(0);
    ROOTS_GONE.put(ctx, &repo, &(gone + 1));
    Ok(())
}

pub(crate) fn is_open(ctx: &QueryCtx) -> Result<bool, Error> {
    let unreached = UNREACHED.get(ctx)?;
    Ok(unreached.is_some_and(|unreached| unreached.open.is_some()))
}

pub(crate) fn so_far(ctx: &QueryCtx) -> Result<Unreached, Error> {
    let mut state = UNREACHED.get(ctx)?.unwrap_or_default();
    state.gone += ROOTS_GONE
        .all(ctx)?
        .iter()
        .map(|(_, gone)| gone)
        .sum::<u64>();
    Ok(state)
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
    let bound = load_bounds(ctx)?.push_walk.min(LET_A_RUN);
    let theirs = STAGED_IN
        .prefix_of(&(by.clone(), repo.clone()))
        .limit(bound);
    let stages = STAGED_IN.scan(ctx, theirs)?;
    let more = stages.len() as u64 == bound;
    if stages.is_empty() {
        return Ok(false);
    }
    for (by, repo, oid) in stages {
        dropped(ctx, (oid, by, repo));
    }
    root_gone(ctx, &repo)?;
    Ok(more)
}

pub(crate) fn bounded(ctx: &QueryCtx, limit: u64) -> Result<u64, Error> {
    if limit == 0 {
        return Err(invalid("limit is at least 1"));
    }
    Ok(limit.min(load_bounds(ctx)?.push_walk))
}

pub(crate) fn unreached(ctx: &ExecCtx, step: UnreachedStep) -> Result<Unreached, Error> {
    placed_node(ctx)?;
    let before = UNREACHED.get(ctx)?.unwrap_or_default();
    let mut state = before.clone();
    match step {
        UnreachedStep::Open => opened(ctx, &mut state)?,
        UnreachedStep::Let {
            base,
            read,
            oids,
            unstaged,
        } => {
            current(ctx, &state, base, read)?;
            let_go(ctx, &mut state, read, (&oids, &unstaged))?;
        }
        UnreachedStep::Close { base, read } => {
            current(ctx, &state, base, read)?;
            closed(ctx, &mut state)?;
        }
        UnreachedStep::Settle { base, oids } => {
            opened_at(&state, base)?;
            within_a_page(ctx, oids.len())?;
            crate::unsettled::settle(ctx, &oids)?;
        }
        UnreachedStep::Unsettle { base, oids } => {
            opened_at(&state, base)?;
            within_a_page(ctx, oids.len())?;
            crate::unsettled::unsettle(ctx, &oids)?;
        }
    }
    if state != before {
        UNREACHED.put(ctx, &state);
    }
    Ok(state)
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
    let bound = load_bounds(ctx)?.push_walk;
    for (repo, gone) in ROOTS_GONE.batch(ctx, None, bound)?.rows {
        ROOTS_GONE.remove(ctx, &repo);
        state.gone += gone;
    }
    if state.gone == state.done {
        return Err(wrong_state("no root went since the last collection"));
    }
    state.open = Some(Collecting {
        at: ctx.env().height,
        gone: state.gone,
    });
    Ok(())
}

fn opened_at(state: &Unreached, base: u64) -> Result<(), Error> {
    match &state.open {
        None => Err(wrong_state("no collection is open")),
        Some(open) if open.at != base => Err(wrong_state(format!(
            "the open collection began at {}, not at {base}",
            open.at
        ))),
        Some(_) => Ok(()),
    }
}

fn current(ctx: &ExecCtx, state: &Unreached, base: u64, read: u64) -> Result<(), Error> {
    opened_at(state, base)?;
    if read < base || read > ctx.env().height {
        return Err(invalid(format!(
            "read {read} is not between the collection's base {base} and this block"
        )));
    }
    Ok(())
}

fn within_a_page(ctx: &ExecCtx, asked: usize) -> Result<(), Error> {
    let bound = load_bounds(ctx)?.push_walk;
    if asked as u64 > bound {
        return Err(invalid(format!(
            "a page holds at most {bound} objects and stages, not {asked}"
        )));
    }
    Ok(())
}

fn let_go(
    ctx: &ExecCtx,
    state: &mut Unreached,
    read: u64,
    (oids, unstaged): (&[Vec<u8>], &[Vec<u8>]),
) -> Result<(), Error> {
    within_a_page(ctx, oids.len() + unstaged.len())?;
    crate::unsettled::told_apart(ctx)?;
    for bytes in oids {
        if !crate::unsettled::may_go(ctx, bytes, read)? {
            continue;
        }
        UNSETTLED.remove(ctx, bytes);
        OBJECTS.remove(ctx, bytes);
        LINKS.remove(ctx, bytes);
        MADE_FROM.remove(ctx, bytes);
        crate::placing::let_go(ctx, bytes)?;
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
    let bound = load_bounds(ctx)?.push_walk;
    for bytes in unstaged {
        crate::unsettled::may_go(ctx, bytes, read)?;
        STAGED.remove(ctx, bytes);
        let theirs = STAGED_BY.prefix_of(bytes).limit(bound);
        for stage in STAGED_BY.scan(ctx, theirs)? {
            dropped(ctx, stage);
        }
    }
    Ok(())
}

fn closed(ctx: &ExecCtx, state: &mut Unreached) -> Result<(), Error> {
    let Some(open) = state.open.take() else {
        return Ok(());
    };
    if crate::unsettled::covered(ctx, open.at)? {
        state.done = open.gone;
    }
    Ok(())
}

pub(crate) fn reaches(ctx: &QueryCtx, oids: &[Vec<u8>]) -> Result<Vec<Vec<Vec<u8>>>, Error> {
    let bounds = load_bounds(ctx)?;
    let bound = bounds.push_walk;
    if oids.len() as u64 > bound {
        return Err(invalid(format!(
            "Reaches reads at most {bound} objects, not {}",
            oids.len()
        )));
    }
    let store = ObjectStore::querying(ctx, &bounds, bound);
    let mut answered: Vec<Vec<Vec<u8>>> = Vec::with_capacity(oids.len());
    for bytes in oids {
        let found = match oid_from(bytes) {
            Some(oid) => children(ctx, &store, &oid),
            None => Ok(Vec::new()),
        };
        let page_spent = !answered.is_empty() && store.is_spent();
        if page_spent {
            break;
        }
        let found = found?;
        answered.push(
            found
                .iter()
                .map(|child| child.as_bytes().to_vec())
                .collect(),
        );
    }
    Ok(answered)
}

pub(crate) fn commits(
    ctx: &QueryCtx,
    packed: bool,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<(Vec<HeldCommit>, Option<Vec<u8>>), Error> {
    let limit = bounded(ctx, limit)?;
    let bounds = load_bounds(ctx)?;
    let store = ObjectStore::querying(ctx, &bounds, bounds.push_walk);
    let mut commits = Vec::new();
    let next = held_page(ctx, &store, packed, after, limit, |oid| {
        commits.extend(held_commit(&store, oid)?);
        Ok(())
    })?;
    Ok((commits, next))
}

// Hands `each` the objects forge holds, loose or packed, after the key `after`, `limit` of them or as
// many as the store's budget reads, and answers where the next page starts.
fn held_page(
    ctx: &QueryCtx,
    store: &ObjectStore,
    packed: bool,
    after: Option<&[u8]>,
    limit: u64,
    mut each: impl FnMut(&Oid) -> Result<(), Error>,
) -> Result<Option<Vec<u8>>, Error> {
    let (oids, next) = if packed {
        let page = PLACES.batch(ctx, after, limit)?;
        let oids: Vec<Vec<u8>> = page.rows.into_iter().map(|(oid, _)| oid).collect();
        (oids, page.next)
    } else {
        let page = OBJECTS.batch(ctx, after, limit)?;
        let oids: Vec<Vec<u8>> = page.rows.into_iter().map(|(oid, ())| oid).collect();
        (oids, page.next)
    };
    let mut last = None;
    for bytes in oids {
        let read = oid_from(&bytes).map_or(Ok(()), |oid| each(&oid));
        if let Some(last) = last.filter(|_| store.is_spent()) {
            return Ok(Some(match packed {
                true => PLACES.key(&last),
                false => OBJECTS.key(&last),
            }));
        }
        read?;
        last = Some(bytes);
    }
    Ok(next)
}

// Writes the row of each commit and tag an earlier build stored without one, a page a run: the loose
// objects, then the packed ones. One this node cannot read keeps none.
pub(crate) fn link_page(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let bounds = load_bounds(ctx)?;
    let (packed, after): (bool, Option<Vec<u8>>) = moves::cursor(after)?.unwrap_or_default();
    let store = ObjectStore::querying(ctx, &bounds, bounds.tree_walk);
    let limit = bounds.tree_walk;
    let next = held_page(ctx, &store, packed, after.as_deref(), limit, |oid| {
        linked(ctx, &store, oid);
        Ok(())
    })?;
    let after = match (packed, next) {
        (_, Some(next)) => (packed, Some(next)),
        (false, None) => (true, None),
        (true, None) => return Ok(None),
    };
    Ok(Some(abi::encode(&after)))
}

pub(crate) fn linked(ctx: &ExecCtx, store: &ObjectStore, oid: &Oid) {
    let names_another = store
        .header(oid)
        .is_ok_and(|header| matches!(header.kind.as_str(), "commit" | "tag"));
    let has_its_row = || store.linked(oid).is_ok_and(|link| link.is_some());
    if !names_another || has_its_row() {
        return;
    }
    let object = store.get(oid).ok().flatten();
    if let Some(row) = object.and_then(|object| row_of(&object, oid.hash())) {
        LINKS.put(ctx, &oid.as_bytes().to_vec(), &row);
    }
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
    let unread = |error: gitcore::Error| storage(format!("object {oid}: {error}"));
    let Some(held) = store.held(oid).map_err(unread)? else {
        if OBJECTS.has(ctx, &oid.as_bytes().to_vec()) {
            return Err(storage(format!(
                "object {oid} is forge's, but this node read none of it: no walk reads it as a leaf"
            )));
        }
        return Ok(Vec::new());
    };
    let base = match &held {
        Held::Packed(place) => place.base.as_ref().map(oid_of),
        Held::Loose(_) => None,
    };
    let Ok(kind) = Kind::parse(held.header().kind.as_bytes()) else {
        return Ok(Vec::new());
    };
    let mut found = match kind {
        Kind::Blob => Vec::new(),
        Kind::Commit | Kind::Tag => match store.link(oid).map_err(unread)? {
            Some(Link::Commit(commit)) => {
                let made = store.made_from(oid).map_err(unread)?;
                let rebased = made.and_then(|made| oid_from(made.rebased.as_ref()?));
                std::iter::once(commit.tree)
                    .chain(commit.parents)
                    .chain(rebased)
                    .collect()
            }
            Some(Link::Tag(object)) => vec![object],
            Some(Link::Tree | Link::Blob) | None => Vec::new(),
        },
        Kind::Tree => {
            let object = store.get(oid).map_err(unread)?;
            let named = object.map(|object| names_of(&object, oid.hash()));
            named.transpose().map_err(unread)?.unwrap_or_default()
        }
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
