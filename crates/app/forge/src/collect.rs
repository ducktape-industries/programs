//! Stale-root collection: a deleted ref starts it; it marks every object a forge root reaches,
//! then lets go of forge's own hold on each object it holds outside that mark, a page a block.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, invalid, unauthorized, wrong_state};
use gitcore::{Commit, Hash, Kind, Objects, Oid, Tag, Tree};

use crate::contract::{
    Change, ChangeState, CollectPhase, CollectStep, Collection, Op, Review, Revision, RootTable,
};
use crate::objects::{ObjectStore, blob_id_of, oid_of};
use crate::state::{
    CHANGES, COLLECT_AGAIN, COLLECTION, FRONTIER, KEPT, OBJECTS, REFS, REVIEWS, STAGED, STATUSES,
    SWEPT, load_bounds, place_of, storage,
};

const TABLES: [RootTable; 4] = [
    RootTable::Refs,
    RootTable::Changes,
    RootTable::Reviews,
    RootTable::Statuses,
];

pub const STAGE_ROOTED_BLOCKS: u64 = 86_400;

pub(crate) fn collect(ctx: &ExecCtx, step: CollectStep) -> Result<(), Error> {
    if !ownership::by_itself(ctx)? {
        return Err(unauthorized(
            "only forge steps its collection: a deleted ref starts one and each step sends the next",
        ));
    }
    let collection = match step {
        CollectStep::Mark { limit } => mark(ctx, limit)?,
        CollectStep::Release { .. } => {
            return Err(invalid(
                "Release is retired: Sweep lets go of every object the mark left",
            ));
        }
        CollectStep::Finish { limit } => finish(ctx, limit)?,
        CollectStep::Sweep { limit } => sweep(ctx, limit)?,
    };
    ctx.set_return_data(abi::encode(&collection));
    Ok(())
}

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

pub(crate) fn root_gone(ctx: &ExecCtx) -> Result<(), Error> {
    let asked = COLLECT_AGAIN.get(ctx)?.unwrap_or(false);
    if asked {
        return Ok(());
    }
    COLLECT_AGAIN.put(ctx, &true);
    let running = COLLECTION
        .get(ctx)?
        .is_some_and(|collection| collection.phase != CollectPhase::Finished);
    if running {
        return Ok(());
    }
    send(ctx, CollectStep::Mark { limit: whole(ctx)? })
}

fn whole(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(load_bounds(ctx)?.push_walk)
}

fn send(ctx: &ExecCtx, step: CollectStep) -> Result<(), Error> {
    ownership::again_next_block(ctx, &Op::Collect { step })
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

pub(crate) fn reached(ctx: &ExecCtx, oids: &[Oid]) -> Result<(), Error> {
    let Some(mut collection) = COLLECTION.get(ctx)? else {
        return Ok(());
    };
    let marking = matches!(
        collection.phase,
        CollectPhase::Roots { .. }
            | CollectPhase::Walking
            | CollectPhase::WalkingStaged
            | CollectPhase::Marked
    );
    if !marking {
        return Ok(());
    }
    let mut queued = false;
    for oid in oids {
        queued |= enqueue(ctx, collection.generation, oid);
    }
    let reopened = queued && collection.phase == CollectPhase::Marked;
    if reopened {
        collection.phase = CollectPhase::WalkingStaged;
        COLLECTION.put(ctx, &collection);
        send(ctx, CollectStep::Mark { limit: whole(ctx)? })?;
    }
    Ok(())
}

pub(crate) fn reached_bytes(ctx: &ExecCtx, bytes: &[Option<&[u8]>]) -> Result<(), Error> {
    let oids: Vec<Oid> = bytes.iter().flatten().filter_map(|b| oid_from(b)).collect();
    reached(ctx, &oids)
}

pub(crate) fn staged(ctx: &ExecCtx, oids: &[Oid]) {
    let height = ctx.env().height;
    for oid in oids {
        STAGED.put(ctx, &oid.as_bytes().to_vec(), &height);
    }
}

pub(crate) fn bounded(ctx: &QueryCtx, limit: u64) -> Result<u64, Error> {
    if limit == 0 {
        return Err(invalid("limit is at least 1"));
    }
    Ok(limit.min(load_bounds(ctx)?.push_walk))
}

fn mark(ctx: &ExecCtx, limit: u64) -> Result<Collection, Error> {
    let limit = bounded(ctx, limit)?;
    let mut collection = begun(ctx)?;
    let sweeping_already = collection.phase == CollectPhase::Marked;
    if sweeping_already {
        return Ok(collection);
    }
    let mut budget = limit;
    while budget > 0 {
        let spent = match collection.phase.clone() {
            CollectPhase::Roots { table, after } => {
                roots(ctx, &mut collection, table, after, budget)?
            }
            CollectPhase::Walking => walk(ctx, &mut collection, budget, staged_roots())?,
            CollectPhase::WalkingStaged => {
                walk(ctx, &mut collection, budget, CollectPhase::Marked)?
            }
            CollectPhase::Marked | CollectPhase::Clearing | CollectPhase::Finished => break,
        };
        budget = budget.saturating_sub(spent.max(1));
    }
    COLLECTION.put(ctx, &collection);
    let marked = collection.phase == CollectPhase::Marked;
    let next = match marked {
        true => CollectStep::Sweep { limit },
        false => CollectStep::Mark { limit },
    };
    send(ctx, next)?;
    Ok(collection)
}

fn begun(ctx: &ExecCtx) -> Result<Collection, Error> {
    let last = COLLECTION.get(ctx)?;
    let generation = match &last {
        None => 1,
        Some(last) => match last.phase {
            CollectPhase::Finished => last.generation + 1,
            CollectPhase::Clearing => {
                return Err(wrong_state(
                    "the last collection is clearing: send Finish until it is finished",
                ));
            }
            _ => return Ok(last.clone()),
        },
    };
    COLLECT_AGAIN.put(ctx, &false);
    SWEPT.put(ctx, &None);
    Ok(Collection {
        generation,
        phase: CollectPhase::Roots {
            table: RootTable::Refs,
            after: None,
        },
        kept: 0,
        released: 0,
        released_bytes: 0,
    })
}

fn roots(
    ctx: &ExecCtx,
    collection: &mut Collection,
    table: RootTable,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<u64, Error> {
    let at = after.as_deref();
    let (found, rows, next) = match table {
        RootTable::Refs => {
            let page = REFS.batch(ctx, at, limit)?;
            let found = page.rows.iter().filter_map(|(_, target)| oid_from(target));
            (found.collect::<Vec<_>>(), page.rows.len(), page.next)
        }
        RootTable::Changes => {
            let page = CHANGES.batch(ctx, at, limit)?;
            let found = page
                .rows
                .iter()
                .flat_map(|(_, change)| change_roots(change));
            (found.collect(), page.rows.len(), page.next)
        }
        RootTable::Reviews => {
            let page = REVIEWS.batch(ctx, at, limit)?;
            let mut found = Vec::new();
            for ((repo, n, _), review) in &page.rows {
                let change = CHANGES.get(ctx, &(repo.clone(), *n))?;
                let open = change.is_some_and(|change| change.state == ChangeState::Open);
                if open {
                    found.extend(review_roots(review));
                }
            }
            (found, page.rows.len(), page.next)
        }
        RootTable::Staged => {
            let page = STAGED.batch(ctx, at, limit)?;
            let now = ctx.env().height;
            let mut found = Vec::new();
            for (oid, staged_at) in &page.rows {
                let expired = staged_at.saturating_add(STAGE_ROOTED_BLOCKS) <= now;
                if expired {
                    STAGED.remove(ctx, oid);
                    continue;
                }
                found.extend(oid_from(oid));
            }
            (found, page.rows.len(), page.next)
        }
        RootTable::Statuses => {
            let page = STATUSES.batch(ctx, at, limit)?;
            let found = page
                .rows
                .iter()
                .filter_map(|((_, commit, _, _), _)| oid_from_hex(commit));
            (found.collect(), page.rows.len(), page.next)
        }
    };
    for oid in &found {
        enqueue(ctx, collection.generation, oid);
    }
    collection.phase = match next {
        Some(after) => CollectPhase::Roots {
            table,
            after: Some(after),
        },
        None => after_table(table),
    };
    Ok(rows as u64)
}

fn staged_roots() -> CollectPhase {
    CollectPhase::Roots {
        table: RootTable::Staged,
        after: None,
    }
}

fn after_table(table: RootTable) -> CollectPhase {
    if table == RootTable::Staged {
        return CollectPhase::WalkingStaged;
    }
    let at = TABLES.iter().position(|named| *named == table);
    let following = at.and_then(|at| TABLES.get(at + 1)).copied();
    match following {
        Some(table) => CollectPhase::Roots { table, after: None },
        None => CollectPhase::Walking,
    }
}

fn walk(
    ctx: &ExecCtx,
    collection: &mut Collection,
    limit: u64,
    walked: CollectPhase,
) -> Result<u64, Error> {
    let generation = collection.generation;
    let pending = FRONTIER.scan(ctx, FRONTIER.prefix_of(&generation).limit(limit))?;
    if pending.is_empty() {
        collection.phase = walked;
        return Ok(0);
    }
    let store = ObjectStore::new(ctx);
    for key in &pending {
        FRONTIER.remove(ctx, key);
        if KEPT.has(ctx, key) {
            continue;
        }
        KEPT.insert(ctx, key);
        OBJECTS.insert(ctx, &key.1);
        collection.kept += 1;
        let Some(oid) = oid_from(&key.1) else {
            continue;
        };
        for child in children(ctx, &store, &oid)? {
            enqueue(ctx, generation, &child);
        }
    }
    Ok(pending.len() as u64)
}

fn children(ctx: &QueryCtx, store: &ObjectStore, oid: &Oid) -> Result<Vec<Oid>, Error> {
    let base = place_of(ctx, oid)?.and_then(|place| place.base);
    let base = base.map(|base| oid_of(&base));
    let Ok(header) = store.header(oid) else {
        return Ok(Vec::new());
    };
    let Ok(kind) = Kind::parse(header.kind.as_bytes()) else {
        return Ok(Vec::new());
    };
    let hash = oid.hash();
    let body = |store: &ObjectStore| -> Result<Vec<u8>, Error> {
        let object = store.get(oid).map_err(|error| storage(error.to_string()))?;
        Ok(object.map(|object| object.body).unwrap_or_default())
    };
    let parsed = |error: gitcore::Error| storage(format!("object {oid}: {error}"));
    let mut found = match kind {
        Kind::Blob => Vec::new(),
        Kind::Commit => {
            let commit = Commit::parse(&body(store)?, hash).map_err(parsed)?;
            std::iter::once(commit.tree).chain(commit.parents).collect()
        }
        Kind::Tree => {
            let tree = Tree::parse(&body(store)?, hash).map_err(parsed)?;
            tree.entries.into_iter().map(|entry| entry.id).collect()
        }
        Kind::Tag => vec![Tag::parse(&body(store)?, hash).map_err(parsed)?.object],
    };
    found.extend(base);
    Ok(found)
}

fn enqueue(ctx: &ExecCtx, generation: u64, oid: &Oid) -> bool {
    let key = (generation, oid.as_bytes().to_vec());
    let known = KEPT.has(ctx, &key) || FRONTIER.has(ctx, &key);
    if known {
        return false;
    }
    FRONTIER.insert(ctx, &key);
    true
}

fn sweep(ctx: &ExecCtx, limit: u64) -> Result<Collection, Error> {
    let limit = bounded(ctx, limit)?;
    let Some(mut collection) = COLLECTION.get(ctx)? else {
        return Err(wrong_state(
            "no collection has marked forge's roots: send Mark first",
        ));
    };
    let marked = collection.phase == CollectPhase::Marked;
    if !marked {
        return Ok(collection);
    }
    let swept = SWEPT.get(ctx)?.flatten();
    let page = OBJECTS.batch(ctx, swept.as_deref(), limit)?;
    for (oid, ()) in &page.rows {
        let kept = KEPT.has(ctx, &(collection.generation, oid.clone()));
        if kept {
            continue;
        }
        OBJECTS.remove(ctx, oid);
        let Some(id) = oid_from(oid).map(|oid| blob_id_of(&oid)) else {
            continue;
        };
        let Some(len) = releasable(ctx, collection.generation, &id) else {
            continue;
        };
        ctx.blob_release(id);
        collection.released += 1;
        collection.released_bytes += len;
    }
    COLLECTION.put(ctx, &collection);
    SWEPT.put(ctx, &page.next);
    let next = match &page.next {
        Some(_) => CollectStep::Sweep { limit },
        None => CollectStep::Finish { limit },
    };
    send(ctx, next)?;
    Ok(collection)
}

fn releasable(ctx: &QueryCtx, generation: u64, id: &BlobId) -> Option<u64> {
    let oid = oid_of(id);
    let kept = KEPT.has(ctx, &(generation, oid.as_bytes().to_vec()));
    if kept {
        return None;
    }
    let header = ctx.blob_stat(*id)?;
    let is_object = Kind::parse(header.kind.as_bytes()).is_ok();
    is_object.then_some(header.len)
}

fn finish(ctx: &ExecCtx, limit: u64) -> Result<Collection, Error> {
    let limit = bounded(ctx, limit)?;
    let Some(mut collection) = COLLECTION.get(ctx)? else {
        return Err(wrong_state("no collection to finish"));
    };
    let finished = collection.phase == CollectPhase::Finished;
    if finished {
        return Err(wrong_state(
            "the collection is finished already: Mark starts the next one",
        ));
    }
    let generation = collection.generation;
    collection.phase = CollectPhase::Clearing;
    let mut room = limit;
    let mut cleared = |set: &store::Set<(u64, Vec<u8>)>, range: Range| -> Result<(), Error> {
        if room == 0 {
            return Ok(());
        }
        let keys = set.scan(ctx, range.limit(room))?;
        room -= keys.len() as u64;
        for key in &keys {
            set.remove(ctx, key);
        }
        Ok(())
    };
    cleared(&KEPT, KEPT.prefix_of(&generation))?;
    cleared(&FRONTIER, FRONTIER.prefix_of(&generation))?;
    let cleared = room > 0;
    if cleared {
        collection.phase = CollectPhase::Finished;
    }
    COLLECTION.put(ctx, &collection);
    let asked_again = COLLECT_AGAIN.get(ctx)?.unwrap_or(false);
    match (cleared, asked_again) {
        (false, _) => send(ctx, CollectStep::Finish { limit })?,
        (true, true) => send(ctx, CollectStep::Mark { limit })?,
        (true, false) => {}
    }
    Ok(collection)
}

fn oid_from(bytes: &[u8]) -> Option<Oid> {
    let hash = match bytes.len() {
        20 => Hash::Sha1,
        32 => Hash::Sha256,
        _ => return None,
    };
    Oid::from_bytes(hash, bytes).ok()
}

fn oid_from_hex(hex: &str) -> Option<Oid> {
    let hash = match hex.len() {
        40 => Hash::Sha1,
        64 => Hash::Sha256,
        _ => return None,
    };
    Oid::from_hex(hash, hex.as_bytes()).ok()
}
