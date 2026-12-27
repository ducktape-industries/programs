//! Histories read by the commits they do not share. Each stretch of a long one that no other side stands
//! on is left out: where a side meets it is looked up by the places `placing` gave, never walked to.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use gitcore::walk::held_without_parents;
use gitcore::{CommitLink, Error, Kind, Link, Object, Objects, Oid, Result};

use crate::objects::{ObjectStore, oid_of};
use crate::placing::MOST_PLACES_A_RUN_GIVES;
use crate::state::OnSpine;

/// Whose question a history is read for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    /// Git's own: a commit has the parents git names.
    AsGit,
    /// A merge's: a rebased commit has the head it was rebased from as one more parent.
    ForAMerge,
}

/// A history as its commits name it, less the stretches of one spine that are left out.
pub(crate) struct Shortened<'a> {
    store: ObjectStore<'a>,
    reads: Reads,
    kept: BTreeMap<Oid, Step>,
}

struct Step {
    parents: Vec<Oid>,
    left_out: u64,
}

impl<'a> Shortened<'a> {
    pub(crate) fn whole(store: ObjectStore<'a>, reads: Reads) -> Shortened<'a> {
        Shortened {
            store,
            reads,
            kept: BTreeMap::new(),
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

    pub(crate) fn of_the_first<'s>(
        store: ObjectStore<'a>,
        mut sides: &'s [Oid],
        long: Oid,
        walk: usize,
    ) -> Result<(Shortened<'a>, &'s [Oid])> {
        loop {
            match Shortened::within(store.clone(), Reads::AsGit, sides, &[long], walk) {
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

    pub(crate) fn within(
        store: ObjectStore<'a>,
        reads: Reads,
        sides: &[Oid],
        long: &[Oid],
        walk: usize,
    ) -> Result<Shortened<'a>> {
        let whole = Shortened::whole(store, reads);
        let Some(top) = whole.longest_spine_under(long, walk)? else {
            return Ok(whole);
        };
        let mut meeting = Meeting::on(&whole, top, walk);
        meeting.come_down_from(&[sides, long].concat())?;
        let kept = match meeting.may_go_on_below_the_spine() {
            true => BTreeMap::new(),
            false => meeting.steps()?,
        };
        Ok(Shortened { kept, ..whole })
    }

    pub(crate) fn is_whole(&self) -> bool {
        self.kept.is_empty()
    }

    pub(crate) fn left_out(&self, id: &Oid) -> u64 {
        self.kept.get(id).map_or(0, |step| step.left_out)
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

    pub(crate) fn reached(&self, tips: &[Oid]) -> Result<BTreeSet<Oid>> {
        let mut left = tips.to_vec();
        let mut reached = BTreeSet::new();
        while let Some(id) = left.pop() {
            if reached.insert(id) {
                left.extend(self.parents(&id)?);
            }
        }
        Ok(reached)
    }

    pub(crate) fn made_from(&self, id: &Oid) -> Result<Vec<Oid>> {
        let Some(made) = self.store.made_from(id)? else {
            return Ok(Vec::new());
        };
        let mut held = Vec::new();
        for named in &made.commits {
            let named = Oid::from_bytes(id.hash(), named)?;
            if self.store.has(&named)? {
                held.push(named);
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
        if let Some(step) = self.kept.get(id) {
            commit.parents = step.parents.clone();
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

    fn down_to(&self, mut at: Placed, depth: u64) -> Result<Placed> {
        while at.row.depth > depth {
            let jumped = self.placed(oid_of(&at.row.jump))?;
            at = match (jumped.row.depth >= depth, at.below()) {
                (false, Some(below)) => self.placed(below)?,
                _ => jumped,
            };
        }
        Ok(at)
    }

    fn meet(&self, one: &Placed, other: &Placed) -> Result<Meets> {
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
}

/// A commit of the spine some side stands on, with its other parents where a side came through them.
struct Kept {
    commit: Placed,
    sides: Option<Vec<Oid>>,
}

/// The depth at which a commit's own way down meets the spine, none on another spine.
type Meets = Option<u64>;

/// The walk from every side down to one spine.
struct Meeting<'s, 'a> {
    history: &'s Shortened<'a>,
    top: Placed,
    walk: usize,
    kept: BTreeMap<u64, Kept>,
    walked: BTreeSet<Oid>,
    trees: BTreeSet<Oid>,
    left: Vec<(Oid, Option<Meets>)>,
    ended_elsewhere: bool,
}

impl<'s, 'a> Meeting<'s, 'a> {
    fn on(history: &'s Shortened<'a>, top: Placed, walk: usize) -> Meeting<'s, 'a> {
        let mut meeting = Meeting {
            history,
            top: top.clone(),
            walk,
            kept: BTreeMap::new(),
            walked: BTreeSet::new(),
            trees: BTreeSet::new(),
            left: Vec::new(),
            ended_elsewhere: false,
        };
        meeting.keep(top);
        meeting
    }

    fn may_go_on_below_the_spine(&self) -> bool {
        self.ended_elsewhere && !self.top.row.reaches_a_root
    }

    fn keep(&mut self, commit: Placed) {
        let kept = self.kept.entry(commit.row.depth);
        kept.or_insert(Kept {
            commit,
            sides: None,
        });
    }

    fn is_on_the_spine(&self, commit: &Placed) -> Result<bool> {
        let meets = self.history.store.meet(&self.top, commit)?;
        Ok(meets == Some(commit.row.depth))
    }

    fn come_down_from(&mut self, tips: &[Oid]) -> Result<()> {
        self.left.extend(tips.iter().map(|tip| (*tip, None)));
        while let Some((id, meets)) = self.left.pop() {
            if self.walked.contains(&id) {
                continue;
            }
            let row = self.history.store.on_spine(&id)?;
            let placed = row.map(|row| Placed { id, row });
            let meets = match (meets, &placed) {
                (Some(meets), _) => meets,
                (None, Some(placed)) => self.history.store.meet(&self.top, placed)?,
                (None, None) => None,
            };
            match placed {
                Some(placed) if meets == Some(placed.row.depth) => self.keep(placed),
                placed => self.go_past(id, placed, meets)?,
            }
        }
        Ok(())
    }

    fn go_past(&mut self, id: Oid, placed: Option<Placed>, meets: Meets) -> Result<()> {
        self.walked.insert(id);
        if self.walked.len() > self.walk {
            return Err(Error::CapReached);
        }
        let parents = self.history.parents(&id)?;
        self.ended_elsewhere |= parents.is_empty();
        let below = placed.and_then(|placed| placed.below());
        for parent in parents {
            let known = (Some(parent) == below).then_some(meets);
            self.left.push((parent, known));
        }
        for by in self.history.store.brought_by(&id)? {
            self.keep_with_its_sides(by)?;
        }
        if self.history.reads == Reads::ForAMerge {
            self.look_at_what_squashes_left(&id)?;
        }
        Ok(())
    }

    fn keep_with_its_sides(&mut self, by: Oid) -> Result<()> {
        let by = self.history.store.placed(by)?;
        let known = self.kept.get(&by.row.depth);
        let has_its_sides = known.is_some_and(|kept| kept.sides.is_some());
        let is_new_here = !has_its_sides && self.is_on_the_spine(&by)?;
        if !is_new_here {
            return Ok(());
        }
        let below = by.below();
        let mut sides = self.history.parents(&by.id)?;
        sides.retain(|side| Some(*side) != below);
        self.left.extend(sides.iter().map(|side| (*side, None)));
        let kept = Kept {
            commit: by,
            sides: Some(sides),
        };
        self.kept.insert(kept.commit.row.depth, kept);
        Ok(())
    }

    fn look_at_what_squashes_left(&mut self, id: &Oid) -> Result<()> {
        let named = self.history.made_from(id)?;
        self.left
            .extend(named.into_iter().map(|named| (named, None)));
        let tree = self.history.commit(id)?.tree;
        match self.trees.insert(tree) {
            true => self.keep_the_deepest_with(tree),
            false => Ok(()),
        }
    }

    fn keep_the_deepest_with(&mut self, tree: Oid) -> Result<()> {
        let mut under = (self.top.row.depth + 1, Vec::new());
        loop {
            let twins = self.history.store.placed_with(&tree, &under)?;
            for (_, twin) in &twins {
                let twin = Oid::from_bytes(tree.hash(), twin)?;
                let twin = self.history.store.placed(twin)?;
                if self.is_on_the_spine(&twin)? {
                    self.keep(twin);
                    return Ok(());
                }
            }
            let Some(last) = twins.last() else {
                return Ok(());
            };
            under = last.clone();
        }
    }

    fn steps(self) -> Result<BTreeMap<Oid, Step>> {
        let mut steps = BTreeMap::new();
        let mut under: Option<Placed> = None;
        for Kept { commit, sides } in self.kept.into_values() {
            let without_its_sides = match (&sides, commit.below()) {
                (Some(_), Some(below)) => self.history.store.placed(below)?.row.holds,
                _ => commit.row.holds - 1,
            };
            let holds_under = under.as_ref().map_or(0, |under| under.row.holds);
            let step = Step {
                parents: (under.iter().map(|under| under.id))
                    .chain(sides.into_iter().flatten())
                    .collect(),
                left_out: without_its_sides.saturating_sub(holds_under),
            };
            steps.insert(commit.id, step);
            under = Some(commit);
        }
        Ok(steps)
    }
}

#[cfg(test)]
mod tests;
