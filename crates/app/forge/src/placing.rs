//! Gives each commit its place on its spine, parents before children, in forge's own run a block after
//! a ref first reaches it. A place rests on the commit's own history alone, so it never changes.
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::vec::IntoIter;

use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use gitcore::walk::held_without_parents;
use gitcore::{CommitLink, Error as GitError, Link, Objects, Oid};

use crate::Op;
use crate::collect::oid_from;
use crate::objects::{ObjectStore, ROW_WRITTEN, blob_id_of, oid_of};
use crate::ops::cap;
use crate::spine::{Placed, Reads, Shortened};
use crate::state::{
    BROUGHT_BY, OnSpine, PLACED_BY_TREE, PLACED_TO, PLACING, PlacedTo, REFS, SPINES, TO_PLACE,
    load_bounds, storage,
};

const ROWS_A_PAGE: u64 = 100;

pub(crate) fn queue(ctx: &ExecCtx, id: &Oid) -> Result<(), Error> {
    if SPINES.has(ctx, &id.as_bytes().to_vec()) {
        return Ok(());
    }
    TO_PLACE.insert(ctx, &(ctx.env().height, id.as_bytes().to_vec()));
    moves::book_apart(ctx, &Op::CarryOn)
}

pub(crate) fn queue_refs(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let page = REFS.batch(ctx, moves::row(after).as_deref(), ROWS_A_PAGE)?;
    for (_, target) in page.rows {
        if !SPINES.has(ctx, &target) {
            TO_PLACE.insert(ctx, &(ctx.env().height, target));
        }
    }
    Ok(page.next)
}

pub(crate) fn let_go(ctx: &ExecCtx, id: &[u8]) -> Result<(), Error> {
    let id = id.to_vec();
    let Some(row) = SPINES.get(ctx, &id)? else {
        return Ok(());
    };
    SPINES.remove(ctx, &id);
    PLACED_BY_TREE.remove(ctx, &(bytes_of(&row.tree), row.depth, id.clone()));
    for start in &row.brought {
        BROUGHT_BY.remove(ctx, &(bytes_of(start), id.clone()));
    }
    Ok(())
}

pub(crate) fn children_first(
    mut places: Vec<(Vec<u8>, OnSpine)>,
    mut others: Vec<Vec<u8>>,
) -> Vec<Oid> {
    places.sort_by_key(|(_, row)| Reverse(row.rank));
    let mut ids: Vec<Vec<u8>> = places.into_iter().map(|(id, _)| id).collect();
    let placed: BTreeSet<Vec<u8>> = ids.iter().cloned().collect();
    others.retain(|id| !placed.contains(id));
    ids.append(&mut others);
    ids.iter().filter_map(|id| oid_from(id)).collect()
}

fn bytes_of(id: &BlobId) -> Vec<u8> {
    oid_of(id).as_bytes().to_vec()
}

pub(crate) fn has_more(ctx: &QueryCtx) -> Result<bool, Error> {
    let came = PLACED_TO.get(ctx)?.unwrap_or_default();
    Ok(came.path > 0 || !queued(ctx, &came, 1)?.is_empty())
}

type Queued = ((u64, Vec<u8>), ());

fn queued(ctx: &QueryCtx, came: &PlacedTo, limit: u64) -> Result<Vec<Queued>, Error> {
    let from = TO_PLACE.key(&came.queued);
    Ok(TO_PLACE.batch(ctx, Some(&from), limit)?.rows)
}

pub(crate) fn page(ctx: &ExecCtx) -> Result<(), Error> {
    let bounds = load_bounds(ctx)?;
    let placing = Placing {
        ctx,
        store: ObjectStore::querying(ctx, &bounds, u64::MAX),
        walk: cap(bounds.log_walk),
        rows: Cell::new(0),
    };
    let mut waits = Waits {
        ctx,
        came: PLACED_TO.get(ctx)?.unwrap_or_default(),
        queued: None,
        path: Vec::new(),
    };
    let mut got_on = false;
    while let Some(id) = waits.next(&placing)? {
        match placing.step(id, &mut waits.path) {
            Ok(()) => got_on = true,
            Err(GitError::CapReached) if got_on => {
                waits.path.push(id);
                break;
            }
            Err(_) => placing.start(id).map_err(crate::ops::refusal_of)?,
        }
        if placing.fills_a_page(&waits.path) {
            break;
        }
    }
    waits.keep()
}

/// What waits for its place. A run takes it up where the one before stopped and never looks for it again.
struct Waits<'a> {
    ctx: &'a ExecCtx,
    came: PlacedTo,
    queued: Option<IntoIter<Queued>>,
    path: Vec<Oid>,
}

impl Waits<'_> {
    fn next(&mut self, placing: &Placing) -> Result<Option<Oid>, Error> {
        if let Some(id) = self.path.pop() {
            return Ok(Some(id));
        }
        let Some(waiting) = self.take()? else {
            return Ok(None);
        };
        placing.store.worked(2 * ROW_WRITTEN);
        placing.wrote(1);
        let unread = || storage("a commit that waits for its place has no object id".to_owned());
        oid_from(&waiting).map(Some).ok_or_else(unread)
    }

    fn take(&mut self) -> Result<Option<Vec<u8>>, Error> {
        if let Some(last) = self.came.path.checked_sub(1) {
            let id = PLACING.get(self.ctx, &last)?;
            PLACING.remove(self.ctx, &last);
            self.came.path = last;
            return Ok(id);
        }
        let queued = match &mut self.queued {
            Some(queued) => queued,
            None => {
                let page = queued(self.ctx, &self.came, ROWS_A_PAGE)?;
                self.queued.insert(page.into_iter())
            }
        };
        let Some((first, ())) = queued.next() else {
            return Ok(None);
        };
        TO_PLACE.remove(self.ctx, &first);
        self.came.queued = first.0;
        Ok(Some(first.1))
    }

    fn keep(mut self) -> Result<(), Error> {
        for id in &self.path {
            PLACING.put(self.ctx, &self.came.path, &id.as_bytes().to_vec());
            self.came.path += 1;
        }
        let before = PLACED_TO.get(self.ctx)?.unwrap_or_default();
        if self.came != before {
            PLACED_TO.put(self.ctx, &self.came);
        }
        Ok(())
    }
}

struct Placing<'a> {
    ctx: &'a ExecCtx,
    store: ObjectStore<'a>,
    walk: usize,
    rows: Cell<u64>,
}

/// What a commit brings onto the longest history among its parents.
struct Brought {
    commits: u64,
    starts: BTreeSet<Oid>,
}

impl Placing<'_> {
    fn wrote(&self, rows: usize) {
        self.rows.set(self.rows.get() + rows as u64);
    }

    fn fills_a_page(&self, path: &[Oid]) -> bool {
        self.rows.get() + path.len() as u64 >= ROWS_A_PAGE
    }

    fn pay_for(&self, rows: usize) -> gitcore::Result<()> {
        match self.store.affords(ROW_WRITTEN * rows as u64) {
            true => Ok(()),
            false => Err(GitError::CapReached),
        }
    }

    fn step(&self, id: Oid, path: &mut Vec<Oid>) -> gitcore::Result<()> {
        if self.store.on_spine(&id)?.is_some() {
            return Ok(());
        }
        let commit = match self.store.linked(&id)? {
            Some(Link::Commit(commit)) => commit,
            Some(Link::Tag(object)) => {
                path.push(object);
                return Ok(());
            }
            _ => return Ok(()),
        };
        let parents = self.stands_on(&id, &commit)?;
        if parents.is_empty() {
            return self.start(id);
        }
        let mut unplaced = Vec::new();
        for parent in &parents {
            let is_a_commit = matches!(self.store.linked(parent)?, Some(Link::Commit(_)));
            if !is_a_commit {
                return self.start(id);
            }
            if self.store.on_spine(parent)?.is_none() {
                unplaced.push(*parent);
            }
        }
        if !unplaced.is_empty() {
            self.pay_for(1 + unplaced.len())?;
            path.push(id);
            path.extend(unplaced);
            return Ok(());
        }
        match self.above(&id, &commit, parents)? {
            Some(row) => self.put(id, row),
            None => self.start(id),
        }
    }

    fn stands_on(&self, id: &Oid, commit: &CommitLink) -> gitcore::Result<Vec<Oid>> {
        let rebased = self.store.rebased_from(id)?;
        Ok(commit.parents.iter().copied().chain(rebased).collect())
    }

    fn rank_of(&self, stands_on: &[Oid]) -> gitcore::Result<u64> {
        let mut rank = 0;
        for under in stands_on {
            let row = self.store.on_spine(under)?;
            rank = rank.max(row.map_or(0, |row| row.rank + 1));
        }
        Ok(rank)
    }

    fn lacks_a_parent(&self, id: &Oid) -> gitcore::Result<bool> {
        match self.store.linked(id)? {
            Some(Link::Commit(commit)) => {
                held_without_parents(&self.store, &self.stands_on(id, &commit)?)
            }
            _ => Ok(true),
        }
    }

    fn above(
        &self,
        id: &Oid,
        commit: &CommitLink,
        mut sides: Vec<Oid>,
    ) -> gitcore::Result<Option<OnSpine>> {
        let mut below: Option<Placed> = None;
        for parent in &commit.parents {
            below = Placed::longer(below, self.store.placed(*parent)?);
        }
        let Some(below) = below else {
            return Ok(None);
        };
        let rank = self.rank_of(&sides)?;
        sides.retain(|side| *side != below.id);
        let of_git: Vec<Oid> = (sides.iter().copied())
            .filter(|side| commit.parents.contains(side))
            .collect();
        let named = self.named_by(id)?;
        let Some(for_a_merge) = self.brought(Reads::ForAMerge, &sides, named, below.id)? else {
            return Ok(None);
        };
        let Some(as_git) = self.brought(Reads::AsGit, &of_git, Vec::new(), below.id)? else {
            return Ok(None);
        };
        let starts = for_a_merge.starts.union(&as_git.starts);
        Ok(Some(OnSpine {
            rank,
            depth: below.row.depth + 1,
            below: Some(blob_id_of(&below.id)),
            jump: self.jump_from(&below)?,
            holds: below.row.holds + as_git.commits + 1,
            reaches_a_root: below.row.reaches_a_root,
            tree: blob_id_of(&commit.tree),
            brought: starts.map(blob_id_of).collect(),
        }))
    }

    fn jump_from(&self, below: &Placed) -> gitcore::Result<BlobId> {
        let jumped = self.store.placed(oid_of(&below.row.jump))?;
        let again = self.store.placed(oid_of(&jumped.row.jump))?;
        let first = below.row.depth - jumped.row.depth;
        let second = jumped.row.depth - again.row.depth;
        Ok(match first == second {
            true => jumped.row.jump,
            false => blob_id_of(&below.id),
        })
    }

    fn named_by(&self, id: &Oid) -> gitcore::Result<Vec<Oid>> {
        let made = self.store.made_from(id)?;
        let named = made.iter().flat_map(|made| &made.commits);
        named
            .map(|named| Oid::from_bytes(id.hash(), named))
            .collect()
    }

    fn brought(
        &self,
        reads: Reads,
        sides: &[Oid],
        mut named: Vec<Oid>,
        below: Oid,
    ) -> gitcore::Result<Option<Brought>> {
        let mut tips = sides.to_vec();
        for id in &named {
            if self.store.has(id)? {
                tips.push(*id);
            }
        }
        if tips.is_empty() {
            return Ok(Some(Brought {
                commits: 0,
                starts: named.into_iter().collect(),
            }));
        }
        let history = Shortened::within(self.store.clone(), reads, &tips, &[below], self.walk)?;
        if history.is_whole() {
            return Ok(None);
        }
        let under = history.reached(&[below])?;
        let mut new = history.reached(sides)?;
        new.retain(|id| !under.contains(id));
        let commits = new.len() as u64;
        for id in &new {
            if self.lacks_a_parent(id)? {
                return Ok(None);
            }
            if reads == Reads::ForAMerge {
                named.extend(self.named_by(id)?);
            }
        }
        new.extend(named.into_iter().filter(|id| !under.contains(id)));
        let mut starts = BTreeSet::new();
        for id in &new {
            let parents = match self.store.has(id)? {
                true => history.parents(id)?,
                false => Vec::new(),
            };
            if !parents.iter().any(|parent| new.contains(parent)) {
                starts.insert(*id);
            }
        }
        Ok(Some(Brought { commits, starts }))
    }

    fn start(&self, id: Oid) -> gitcore::Result<()> {
        let Some(Link::Commit(commit)) = self.store.linked(&id)? else {
            return Ok(());
        };
        let row = OnSpine {
            rank: self.rank_of(&self.stands_on(&id, &commit)?)?,
            depth: 0,
            below: None,
            jump: blob_id_of(&id),
            holds: 1,
            reaches_a_root: commit.parents.is_empty(),
            tree: blob_id_of(&commit.tree),
            brought: Vec::new(),
        };
        self.store.worked(2 * ROW_WRITTEN);
        self.write(id, row);
        Ok(())
    }

    fn put(&self, id: Oid, row: OnSpine) -> gitcore::Result<()> {
        self.pay_for(2 + row.brought.len())?;
        self.write(id, row);
        Ok(())
    }

    fn write(&self, id: Oid, row: OnSpine) {
        let key = id.as_bytes().to_vec();
        SPINES.put(self.ctx, &key, &row);
        PLACED_BY_TREE.insert(self.ctx, &(bytes_of(&row.tree), row.depth, key.clone()));
        for start in &row.brought {
            BROUGHT_BY.insert(self.ctx, &(bytes_of(start), key.clone()));
        }
        self.wrote(2 + row.brought.len());
        self.store.now_on_spine(id, row);
    }
}
