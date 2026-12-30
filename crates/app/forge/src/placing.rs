//! Gives each commit its place on its spine, parents before children, in forge's own run a block after
//! a ref first reaches it. A place rests on the commit's own history alone, so it never changes.
use std::collections::BTreeSet;
use std::vec::IntoIter;

use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use gitcore::walk::held_without_parents;
use gitcore::{CommitLink, Error as GitError, Link, Objects, Oid};

use crate::Op;
use crate::bringing::Bringing;
use crate::held::oid_from;
use crate::objects::{BUDGET, ObjectStore, ROW_WRITTEN, blob_id_of, oid_of};
use crate::ops::cap;
use crate::spine::{Placed, Reads};
use crate::state::{
    BROUGHT_BY, LANDED_IN, MADE_FROM, OnSpine, PLACED_BY_TREE, PLACED_TO, PLACING, PlacedTo, REFS,
    SPINES, TAKEN_IN_BY, TO_PLACE, load_bounds, storage,
};

const ROWS_A_PAGE: u64 = 100;
const ROWS_OF_A_PLACE: usize = 2;
const ROWS_OF_ONE_THAT_LANDS: u64 = 2;
const MOST_THAT_LAND_BY_ROWS: u64 = BUDGET / 2 / (ROWS_OF_ONE_THAT_LANDS * ROW_WRITTEN);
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

/// How many rows went with the place. The commit's row in `MADE_FROM` names some of them, so it goes after this.
pub(crate) fn let_go(ctx: &ExecCtx, id: &[u8]) -> Result<u64, Error> {
    let id = id.to_vec();
    let Some(row) = SPINES.get(ctx, &id)? else {
        return Ok(0);
    };
    SPINES.remove(ctx, &id);
    PLACED_BY_TREE.remove(ctx, &(bytes_of(&row.tree), row.depth, id.clone()));
    let made = MADE_FROM.get(ctx, &id)?.map(|made| made.commits);
    let landed = made
        .filter(|made| land_by_rows(made.len()))
        .unwrap_or_default();
    let rows = ROWS_OF_A_PLACE + 2 * (row.brought.len() + landed.len());
    for start in &row.brought {
        let by = (bytes_of(start), id.clone());
        BROUGHT_BY.remove(ctx, &by);
        TAKEN_IN_BY.remove(ctx, &by);
    }
    for landed in landed {
        let by = (landed, id.clone());
        BROUGHT_BY.remove(ctx, &by);
        LANDED_IN.remove(ctx, &by);
    }
    Ok(rows as u64)
}

fn land_by_rows(commits: usize) -> bool {
    commits as u64 <= MOST_THAT_LAND_BY_ROWS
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
        if placing.rows_spent(&waits.path) >= ROWS_A_PAGE {
            break;
        }
    }
    let spent = placing.rows_spent(&waits.path);
    waits.keep()?;
    Ok(spent)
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
        placing.store.worked(ROW_WRITTEN);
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
}

/// What a commit brings onto the longest history among its parents: how many commits, the ones a walk is led to
/// it from, the sides it is the first to take in, and what lands in it whole.
struct Brought {
    commits: u64,
    starts: BTreeSet<Oid>,
    taken_in: BTreeSet<Oid>,
    landed: BTreeSet<Oid>,
}

/// A place, and what stands in `TAKEN_IN_BY` and in `LANDED_IN` beside it.
struct Place {
    row: OnSpine,
    taken_in: BTreeSet<Oid>,
    landed: BTreeSet<Oid>,
}

impl Place {
    fn rows(&self) -> usize {
        ROWS_OF_A_PLACE + self.row.brought.len() + self.taken_in.len() + 2 * self.landed.len()
    }
}

impl Placing<'_> {
    fn rows_spent(&self, path: &[Oid]) -> u64 {
        let spent = BUDGET.saturating_sub(self.store.fuel_left());
        spent / ROW_WRITTEN + path.len() as u64
    }

    fn has_left_for(&self, rows: usize) -> gitcore::Result<()> {
        match self.store.fuel_left() >= ROW_WRITTEN * rows as u64 {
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
            self.has_left_for(1 + unplaced.len())?;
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
        let made = self.store.made_of(id)?.into_iter().collect();
        let Some(for_a_merge) = self.brought(Reads::ForAMerge, &sides, made, &below)? else {
            return Ok(None);
        };
        let Some(as_git) = self.brought(Reads::AsGit, &of_git, BTreeSet::new(), &below)? else {
            return Ok(None);
        };
        let brought = &(&for_a_merge.starts | &as_git.starts) | &for_a_merge.taken_in;
        let row = OnSpine {
            depth: below.row.depth + 1,
            below: Some(blob_id_of(&below.id)),
            jump: self.jump_from(&below)?,
            holds: below.row.holds + as_git.commits + 1,
            reaches_a_root: below.row.reaches_a_root,
            tree: blob_id_of(&commit.tree),
            brought: brought.iter().map(blob_id_of).collect(),
        };
        Ok(Some(Place {
            row,
            taken_in: for_a_merge.taken_in,
            landed: for_a_merge.landed,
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

    fn brought(
        &self,
        reads: Reads,
        sides: &[Oid],
        made: BTreeSet<Oid>,
        below: &Placed,
    ) -> gitcore::Result<Option<Brought>> {
        let mut onto = Bringing::onto(self.store.clone(), reads, below.clone(), self.walk);
        onto.walk(sides)?;
        let mut new = onto.new_ones();
        let commits = new.len() as u64;
        let mut taken_in: BTreeSet<Oid> = sides.iter().copied().collect();
        taken_in.retain(|side| new.contains(side));
        let a_squash_below_leads_past_them = !onto.squashes_of(&new)?.is_empty();
        if a_squash_below_leads_past_them {
            taken_in.clear();
        }
        let mut named = made.clone();
        for id in &new {
            if self.lacks_a_parent(id)? {
                return Ok(None);
            }
            if reads == Reads::ForAMerge {
                named.extend(self.store.made_of(id)?);
            }
        }
        let mut gone = BTreeSet::new();
        for id in &named {
            if !self.store.has(id)? {
                gone.insert(*id);
            }
        }
        let held = |ids: &BTreeSet<Oid>| -> Vec<Oid> { ids.difference(&gone).copied().collect() };
        let mut through = onto.over_again().that_ends_at_what_landed();
        through.walk(&held(&made))?;
        let landed = self.landed_whole(&through, &made)?;
        taken_in.extend(sides.iter().filter(|side| landed.contains(*side)));
        through.walk(&held(&named))?;
        let is_all_known =
            !onto.may_go_on_below_the_spine() && !through.may_go_on_below_the_spine();
        if !is_all_known {
            return Ok(None);
        }
        new.extend(named.iter().filter(|id| !through.holds(id)));
        let has_landed = |id: &Oid| landed.contains(id) || onto.landed().contains(id);
        let mut starts = BTreeSet::new();
        for id in &new {
            let mut parents = match gone.contains(id) {
                true => Vec::new(),
                false => onto.parents(id)?,
            };
            parents.retain(|parent| new.contains(parent));
            if parents.is_empty() {
                starts.insert(*id);
            }
            if !has_landed(id) {
                starts.extend(parents.into_iter().filter(has_landed));
            }
        }
        Ok(Some(Brought {
            commits,
            starts,
            taken_in,
            landed,
        }))
    }

    /// What lands whole in a commit made from `made`, so that its spine holds all beneath it too: each of them
    /// that landed in none before it. None does where a commit beneath them is left out.
    fn landed_whole(
        &self,
        through: &Bringing,
        made: &BTreeSet<Oid>,
    ) -> gitcore::Result<BTreeSet<Oid>> {
        if !land_by_rows(made.len()) {
            return Ok(BTreeSet::new());
        }
        let landed = &through.new_ones() - &through.made_into_what_it_holds()?;
        for id in &landed {
            let is_left_out = !made.contains(id) || self.lacks_a_parent(id)?;
            if is_left_out {
                return Ok(BTreeSet::new());
            }
        }
        Ok(landed)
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
        let place = Place {
            row,
            taken_in: BTreeSet::new(),
            landed: BTreeSet::new(),
        };
        self.write(id, place);
        Ok(())
    }

    fn put(&self, id: Oid, place: Place) -> gitcore::Result<()> {
        self.has_left_for(place.rows())?;
        self.write(id, place);
        Ok(())
    }

    fn write(&self, id: Oid, place: Place) {
        self.store.worked(ROW_WRITTEN * place.rows() as u64);
        let Place {
            row,
            taken_in,
            landed,
        } = place;
        let key = id.as_bytes().to_vec();
        SPINES.put(self.ctx, &key, &row);
        PLACED_BY_TREE.insert(self.ctx, &(bytes_of(&row.tree), row.depth, key.clone()));
        for start in &row.brought {
            BROUGHT_BY.insert(self.ctx, &(bytes_of(start), key.clone()));
        }
        for landed in landed {
            let by = (landed.as_bytes().to_vec(), key.clone());
            BROUGHT_BY.insert(self.ctx, &by);
            LANDED_IN.insert(self.ctx, &by);
        }
        for taken in taken_in {
            TAKEN_IN_BY.insert(self.ctx, &(taken.as_bytes().to_vec(), key.clone()));
        }
        self.store.now_on_spine(id, row);
    }
}
