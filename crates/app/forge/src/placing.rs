//! Gives each commit its place on its spine, parents before children, in forge's own run a block after
//! a ref first reaches it. A place rests on the commit's own history alone, so it never changes.
use std::cell::Cell;
use std::collections::BTreeSet;
use std::vec::IntoIter;

use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use gitcore::walk::held_without_parents;
use gitcore::{CommitLink, Error as GitError, Link, Objects, Oid};

use crate::Op;
use crate::bringing::Bringing;
use crate::held::oid_from;
use crate::objects::{ObjectStore, ROW_WRITTEN, blob_id_of, oid_of};
use crate::ops::cap;
use crate::spine::{Placed, Reads};
use crate::state::{
    BROUGHT_BY, OnSpine, PLACED_BY_TREE, PLACED_TO, PLACING, PlacedTo, REFS, SPINES, TAKEN_IN_BY,
    TO_PLACE, load_bounds, storage,
};

const ROWS_A_PAGE: u64 = 100;
const ROWS_OF_A_PLACE: usize = 2;
pub(crate) const MOST_PLACES_A_RUN_GIVES: usize = ROWS_A_PAGE as usize / ROWS_OF_A_PLACE;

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
        let by = (bytes_of(start), id.clone());
        BROUGHT_BY.remove(ctx, &by);
        TAKEN_IN_BY.remove(ctx, &by);
    }
    Ok(())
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

pub(crate) fn page(ctx: &ExecCtx) -> Result<u64, Error> {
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
    let written = placing.rows.get() + waits.path.len() as u64;
    waits.keep()?;
    Ok(written)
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

/// What a commit brings onto the longest history among its parents, and the sides it is the first to take in.
struct Brought {
    commits: u64,
    starts: BTreeSet<Oid>,
    taken_in: BTreeSet<Oid>,
}

struct Place {
    row: OnSpine,
    taken_in: BTreeSet<Oid>,
}

impl Place {
    fn rows(&self) -> usize {
        ROWS_OF_A_PLACE + self.row.brought.len() + self.taken_in.len()
    }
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
            Some(place) => self.put(id, place),
            None => self.start(id),
        }
    }

    fn stands_on(&self, id: &Oid, commit: &CommitLink) -> gitcore::Result<Vec<Oid>> {
        let rebased = self.store.rebased_from(id)?;
        Ok(commit.parents.iter().copied().chain(rebased).collect())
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
    ) -> gitcore::Result<Option<Place>> {
        let mut below: Option<Placed> = None;
        for parent in &commit.parents {
            below = Placed::longer(below, self.store.placed(*parent)?);
        }
        let Some(below) = below else {
            return Ok(None);
        };
        sides.retain(|side| *side != below.id);
        let of_git: Vec<Oid> = (sides.iter().copied())
            .filter(|side| commit.parents.contains(side))
            .collect();
        let named = self.named_by(id)?;
        let Some(for_a_merge) = self.brought(Reads::ForAMerge, &sides, named, &below)? else {
            return Ok(None);
        };
        let Some(as_git) = self.brought(Reads::AsGit, &of_git, Vec::new(), &below)? else {
            return Ok(None);
        };
        let taken_in = for_a_merge.taken_in;
        let mut brought = for_a_merge.starts;
        brought.extend(as_git.starts);
        brought.extend(&taken_in);
        let row = OnSpine {
            depth: below.row.depth + 1,
            below: Some(blob_id_of(&below.id)),
            jump: self.jump_from(&below)?,
            holds: below.row.holds + as_git.commits + 1,
            reaches_a_root: below.row.reaches_a_root,
            tree: blob_id_of(&commit.tree),
            brought: brought.iter().map(blob_id_of).collect(),
        };
        Ok(Some(Place { row, taken_in }))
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
        below: &Placed,
    ) -> gitcore::Result<Option<Brought>> {
        let mut onto = Bringing::onto(self.store.clone(), reads, below.clone(), self.walk);
        onto.walk(sides)?;
        let mut new = onto.new_ones();
        let commits = new.len() as u64;
        let taken_in = sides.iter().copied().filter(|side| new.contains(side));
        let taken_in = taken_in.collect();
        for id in &new {
            if self.lacks_a_parent(id)? {
                return Ok(None);
            }
            if reads == Reads::ForAMerge {
                named.extend(self.named_by(id)?);
            }
        }
        let named: BTreeSet<Oid> = named.into_iter().collect();
        let mut gone = BTreeSet::new();
        for id in &named {
            if !self.store.has(id)? {
                gone.insert(*id);
            }
        }
        let still_held: Vec<Oid> = named.difference(&gone).copied().collect();
        onto.walk(&still_held)?;
        if onto.may_go_on_below_the_spine() {
            return Ok(None);
        }
        new.extend(named.into_iter().filter(|id| !onto.holds(id)));
        let mut starts = BTreeSet::new();
        for id in &new {
            let parents = match gone.contains(id) {
                true => Vec::new(),
                false => onto.parents(id)?,
            };
            if !parents.iter().any(|parent| new.contains(parent)) {
                starts.insert(*id);
            }
        }
        Ok(Some(Brought {
            commits,
            starts,
            taken_in,
        }))
    }

    fn start(&self, id: Oid) -> gitcore::Result<()> {
        let Some(Link::Commit(commit)) = self.store.linked(&id)? else {
            return Ok(());
        };
        let row = OnSpine {
            depth: 0,
            below: None,
            jump: blob_id_of(&id),
            holds: 1,
            reaches_a_root: commit.parents.is_empty(),
            tree: blob_id_of(&commit.tree),
            brought: Vec::new(),
        };
        self.store.worked(ROW_WRITTEN * ROWS_OF_A_PLACE as u64);
        let taken_in = BTreeSet::new();
        self.write(id, Place { row, taken_in });
        Ok(())
    }

    fn put(&self, id: Oid, place: Place) -> gitcore::Result<()> {
        self.pay_for(place.rows())?;
        self.write(id, place);
        Ok(())
    }

    fn write(&self, id: Oid, place: Place) {
        self.wrote(place.rows());
        let Place { row, taken_in } = place;
        let key = id.as_bytes().to_vec();
        SPINES.put(self.ctx, &key, &row);
        PLACED_BY_TREE.insert(self.ctx, &(bytes_of(&row.tree), row.depth, key.clone()));
        for start in &row.brought {
            BROUGHT_BY.insert(self.ctx, &(bytes_of(start), key.clone()));
        }
        for side in taken_in {
            TAKEN_IN_BY.insert(self.ctx, &(side.as_bytes().to_vec(), key.clone()));
        }
        self.store.now_on_spine(id, row);
    }
}
