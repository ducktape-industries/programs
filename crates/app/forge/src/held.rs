//! The objects forge holds, by their ids: what each one names, and the commits among them.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid};
use gitcore::{Commit, Hash, Kind, Link, Objects, Oid};

use crate::HeldCommit;
use crate::objects::{Held, ObjectStore, names_of, names_once, oid_of, row_of, stored};
use crate::state::{LINKS, NAMED, OBJECTS, PLACES, bounded, load_bounds, storage};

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
        loose_page(ctx, after, limit)?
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

type Page = (Vec<Vec<u8>>, Option<Vec<u8>>);

// What landed and what may still go, in one order.
fn loose_page(ctx: &QueryCtx, after: Option<&[u8]>, limit: u64) -> Result<Page, Error> {
    let landed = OBJECTS.batch(ctx, after, limit)?;
    let last = after.and_then(|after| after.get(OBJECTS.prefix().len()..));
    let after = last.map(|last| [NAMED.prefix().as_bytes(), last].concat());
    let not_landed = NAMED.batch(ctx, after.as_deref(), limit)?;
    let lacked: BTreeSet<Vec<u8>> = (not_landed.rows.iter())
        .filter(|(_, named)| !named.is_held())
        .map(|(oid, _)| oid.clone())
        .collect();
    let mut oids: Vec<Vec<u8>> = landed.rows.into_iter().map(|(oid, ())| oid).collect();
    oids.extend(not_landed.rows.into_iter().map(|(oid, _)| oid));
    oids.sort();
    let is_past_the_page = oids.len() as u64 > limit;
    oids.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let goes_on = is_past_the_page || landed.next.is_some() || not_landed.next.is_some();
    let last = oids.last().filter(|_| goes_on);
    let next = last.map(|last| OBJECTS.key(last));
    oids.retain(|oid| !lacked.contains(oid));
    Ok((oids, next))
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

pub(crate) fn names_of_held(store: &ObjectStore, oid: &Oid) -> gitcore::Result<BTreeSet<Oid>> {
    let names_none = store.header(oid)?.kind == Kind::Blob.as_str();
    if names_none {
        return Ok(BTreeSet::new());
    }
    let object = store.get(oid)?;
    let object = object.ok_or(gitcore::Error::MissingObject(*oid))?;
    let mut names = names_once(&object, oid.hash());
    names.extend(store.rebased_from(oid)?);
    Ok(names)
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
        if stored(ctx, oid)? {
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
