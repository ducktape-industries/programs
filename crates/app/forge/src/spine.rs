//! Histories read by the commits they do not share. What only the longest of them holds is left out
//! (`spine/levels.rs`): where another one stands on it is looked up by the places `placing` gave.
use std::collections::BTreeSet;
use std::rc::Rc;

use gitcore::walk::held_without_parents;
use gitcore::{CommitLink, Error, Kind, Link, Object, Objects, Oid, Result};

use crate::objects::{ObjectStore, oid_of};
use crate::placing::MOST_PLACES_A_RUN_GIVES;
use crate::state::OnSpine;

mod levels;

use levels::LeftIn;

/// Whose question a history is read for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    /// Git's own: a commit has the parents git names.
    AsGit,
    /// A merge's: a rebased commit has the head it was rebased from as one more parent.
    ForAMerge,
}

/// Histories as their commits name them, less the stretches that are left out; `left_in` is none where nothing is.
pub(crate) struct Shortened<'a> {
    store: ObjectStore<'a>,
    reads: Reads,
    left_in: Option<LeftIn>,
}

impl<'a> Shortened<'a> {
    pub(crate) fn whole(store: ObjectStore<'a>, reads: Reads) -> Shortened<'a> {
        Shortened {
            store,
            reads,
            left_in: None,
        }
    }

    pub(crate) fn between(
        store: ObjectStore<'a>,
        reads: Reads,
        sides: &[Oid],
        long: &[Oid],
        walk: usize,
    ) -> Result<Shortened<'a>> {
        match Shortened::within(store.clone(), reads, sides, long, walk) {
            Err(Error::CapReached | Error::Storage) => Ok(Shortened::whole(store, reads)),
            read => read,
        }
    }

    /// `into` beside as many of the first `sides` as one read fits.
    pub(crate) fn of_the_first<'s>(
        store: ObjectStore<'a>,
        mut sides: &'s [Oid],
        into: Oid,
        walk: usize,
    ) -> Result<(Shortened<'a>, &'s [Oid])> {
        loop {
            match Shortened::beside(store.clone(), sides, into, walk) {
                Err(Error::CapReached) if sides.len() > 1 => {
                    sides = &sides[..sides.len().div_ceil(2)];
                }
                Err(Error::CapReached | Error::Storage) => {
                    return Ok((Shortened::whole(store, Reads::AsGit), sides));
                }
                read => return Ok((read?, sides)),
            }
        }
    }

    /// The longest of them all is the one not walked, so a side far ahead costs what `into` holds beside it.
    fn beside(
        store: ObjectStore<'a>,
        sides: &[Oid],
        into: Oid,
        walk: usize,
    ) -> Result<Shortened<'a>> {
        let mut long = vec![into];
        for side in sides {
            if store.on_spine(side)?.is_some() {
                long.push(*side);
            }
        }
        Shortened::within(store, Reads::AsGit, sides, &long, walk)
    }

    pub(crate) fn within(
        store: ObjectStore<'a>,
        reads: Reads,
        sides: &[Oid],
        long: &[Oid],
        walk: usize,
    ) -> Result<Shortened<'a>> {
        let whole = Shortened::whole(store, reads);
        let left_in = match whole.longest_spine_under(long, walk)? {
            Some(longest) => whole.shared_by(&[sides, long].concat(), longest, walk)?,
            None => None,
        };
        Ok(Shortened { left_in, ..whole })
    }

    pub(crate) fn left_in(&self) -> Option<&BTreeSet<Oid>> {
        self.left_in.as_ref().map(|left_in| &left_in.commits)
    }

    pub(crate) fn left_out(&self, id: &Oid) -> u64 {
        let left_in = self.left_in.as_ref();
        let step = left_in.and_then(|left_in| left_in.steps.get(id));
        step.map_or(0, |step| step.left_out)
    }

    fn longest_spine_under(&self, tips: &[Oid], walk: usize) -> Result<Option<Placed>> {
        let most_without_a_place = walk.min(MOST_PLACES_A_RUN_GIVES);
        let mut left = tips.to_vec();
        let mut unplaced = BTreeSet::new();
        let mut longest: Option<Placed> = None;
        while let Some(id) = left.pop() {
            if let Some(row) = self.store.on_spine(&id)? {
                longest = Placed::longer(longest, Placed { id, row });
                continue;
            }
            if !unplaced.insert(id) {
                continue;
            }
            if unplaced.len() > most_without_a_place {
                return Ok(None);
            }
            left.extend(self.parents(&id)?);
        }
        Ok(longest)
    }

    pub(crate) fn commit(&self, id: &Oid) -> Result<CommitLink> {
        match self.link(id)?.ok_or(Error::MissingObject(*id))? {
            Link::Commit(commit) => Ok(commit),
            _ => Err(Error::WrongKind {
                id: *id,
                expected: Kind::Commit,
            }),
        }
    }

    pub(crate) fn parents(&self, id: &Oid) -> Result<Vec<Oid>> {
        let parents = self.commit(id)?.parents;
        match held_without_parents(&self.store, &parents)? {
            true => Ok(Vec::new()),
            false => Ok(parents),
        }
    }

    fn made_from(&self, id: &Oid) -> Result<Vec<Oid>> {
        self.held_of(self.store.made_of(id)?)
    }

    fn held_of(&self, commits: Vec<Oid>) -> Result<Vec<Oid>> {
        let mut held = Vec::new();
        for id in commits {
            if self.store.has(&id)? {
                held.push(id);
            }
        }
        Ok(held)
    }
}

impl Objects for Shortened<'_> {
    fn get(&self, id: &Oid) -> Result<Option<Object>> {
        self.store.get(id)
    }

    fn has(&self, id: &Oid) -> Result<bool> {
        self.store.has(id)
    }

    fn link(&self, id: &Oid) -> Result<Option<Link>> {
        let mut commit = match self.store.link(id)? {
            Some(Link::Commit(commit)) => commit,
            another => return Ok(another),
        };
        let left_in = self.left_in.as_ref();
        if let Some(step) = left_in.and_then(|left_in| left_in.steps.get(id)) {
            commit.parents = step.stands_on.clone();
            return Ok(Some(Link::Commit(commit)));
        }
        if self.reads == Reads::ForAMerge {
            let rebased = self.store.rebased_from(id)?;
            let is_held = match &rebased {
                Some(rebased) => self.store.has(rebased)?,
                None => false,
            };
            commit.parents.extend(rebased.filter(|_| is_held));
        }
        Ok(Some(Link::Commit(commit)))
    }
}

/// A commit and its place.
#[derive(Clone)]
pub(crate) struct Placed {
    pub id: Oid,
    pub row: Rc<OnSpine>,
}

impl Placed {
    pub(crate) fn longer(first: Option<Placed>, other: Placed) -> Option<Placed> {
        first
            .filter(|first| first.row.holds >= other.row.holds)
            .or(Some(other))
    }

    pub(crate) fn below(&self) -> Option<Oid> {
        self.row.below.as_ref().map(oid_of)
    }
}

impl ObjectStore<'_> {
    pub(crate) fn placed(&self, id: Oid) -> Result<Placed> {
        let row = self.on_spine(&id)?.ok_or(Error::Storage)?;
        Ok(Placed { id, row })
    }

    pub(crate) fn down_to(&self, mut at: Placed, depth: u64) -> Result<Placed> {
        while at.row.depth > depth {
            let jumped = self.placed(oid_of(&at.row.jump))?;
            at = match (jumped.row.depth >= depth, at.below()) {
                (false, Some(below)) => self.placed(below)?,
                _ => jumped,
            };
        }
        Ok(at)
    }

    fn meet(&self, one: &Placed, other: &Placed) -> Result<Option<u64>> {
        let depth = one.row.depth.min(other.row.depth);
        let mut one = self.down_to(one.clone(), depth)?;
        let mut other = self.down_to(other.clone(), depth)?;
        while one.id != other.id {
            let (Some(below_one), Some(below_other)) = (one.below(), other.below()) else {
                return Ok(None);
            };
            let (next_one, next_other) = match one.row.jump == other.row.jump {
                true => (below_one, below_other),
                false => (oid_of(&one.row.jump), oid_of(&other.row.jump)),
            };
            (one, other) = (self.placed(next_one)?, self.placed(next_other)?);
        }
        Ok(Some(one.row.depth))
    }

    fn first_off_the_line_of(&self, line: &Oid, id: Oid) -> Result<Oid> {
        let (Some(row), Some(line_row)) = (self.on_spine(&id)?, self.on_spine(line)?) else {
            return Ok(id);
        };
        let placed = Placed { id, row };
        let line = Placed {
            id: *line,
            row: line_row,
        };
        let first_apart = self.meet(&placed, &line)?.map_or(0, |depth| depth + 1);
        Ok(self.down_to(placed, first_apart)?.id)
    }
}

#[cfg(test)]
mod tests;
