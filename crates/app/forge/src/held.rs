//! The objects forge holds, by their ids: what each one names, the commits among them, and what an
//! earlier build stored without its rows.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use gitcore::{Commit, Hash, Kind, Link, Objects, Oid};

use crate::objects::{Held, ObjectStore, blob_id_of, names_of, oid_of, row_of};
use crate::state::{LINKS, OBJECTS, PLACES, bounded, load_bounds, place_of, storage};
use crate::{Change, ChangeState, HeldCommit, Review, Revision};

/// What `change` stands on beside its branches.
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

/// Lists each of `oids` that stands by its blob alone, with a hold of forge's own.
pub(crate) fn listed<'o>(
    ctx: &ExecCtx,
    oids: impl IntoIterator<Item = &'o Oid>,
) -> Result<(), Error> {
    for oid in oids {
        let is_listed = OBJECTS.has(ctx, &oid.as_bytes().to_vec());
        if !is_listed {
            listed_late(ctx, oid)?;
        }
    }
    Ok(())
}

fn listed_late(ctx: &ExecCtx, oid: &Oid) -> Result<(), Error> {
    let header = match place_of(ctx, oid)? {
        Some(_) => None,
        None => ctx.blob_stat(blob_id_of(oid)),
    };
    let is_an_object = header.is_some_and(|header| Kind::parse(header.kind.as_bytes()).is_ok());
    if !is_an_object {
        return Ok(());
    }
    let key = oid.as_bytes().to_vec();
    ctx.blob_hold_on(blob_id_of(oid), OBJECTS.key(&key))?;
    OBJECTS.insert(ctx, &key);
    linked(ctx, &ObjectStore::new(ctx), oid);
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

fn linked(ctx: &ExecCtx, store: &ObjectStore, oid: &Oid) {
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
