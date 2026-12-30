//! What a commit brings onto the spine below it. A walk down its other sides ends at the spine, or at a commit
//! that one of the spine took in whole, since the spine holds all beneath that one too: so a commit's place
//! costs what the commit brings, however often and however much its spine was merged into before.
use std::collections::BTreeSet;

use gitcore::{Error, Oid, Result};

use crate::objects::ObjectStore;
use crate::spine::{Placed, Reads, Shortened};

/// A walk down a commit's other sides: `ends`, where it stopped, `held`, what the spine holds of the rest,
/// `met`, the commits of the spine that brought any of it, and `landed`, what a squash there was made from.
/// It reads `left_to_walk` commits more at most.
pub(crate) struct Bringing<'a> {
    store: ObjectStore<'a>,
    history: Shortened<'a>,
    reads: Reads,
    spine: Placed,
    ends_at_what_landed: bool,
    left_to_walk: usize,
    walked: BTreeSet<Oid>,
    ends: BTreeSet<Oid>,
    held: BTreeSet<Oid>,
    met: BTreeSet<Oid>,
    landed: BTreeSet<Oid>,
    ended_elsewhere: bool,
}

/// A commit of the spine that brought another one in: a merge that took it in whole as a side, or a squash that
/// it landed in whole.
struct BroughtBy {
    id: Oid,
    sides: Vec<Oid>,
    took_it_in: bool,
    landed_it: bool,
}

impl BroughtBy {
    fn sides_but_one_taken_in(&self, id: &Oid) -> Vec<Oid> {
        let is_left = |side: &&Oid| !self.took_it_in || *side != id;
        self.sides.iter().filter(is_left).copied().collect()
    }
}

impl<'a> Bringing<'a> {
    pub(crate) fn onto(
        store: ObjectStore<'a>,
        reads: Reads,
        spine: Placed,
        walk: usize,
    ) -> Bringing<'a> {
        Bringing {
            history: Shortened::whole(store.clone(), reads),
            store,
            reads,
            spine,
            ends_at_what_landed: false,
            left_to_walk: walk,
            walked: BTreeSet::new(),
            ends: BTreeSet::new(),
            held: BTreeSet::new(),
            met: BTreeSet::new(),
            landed: BTreeSet::new(),
            ended_elsewhere: false,
        }
    }

    pub(crate) fn that_ends_at_what_landed(self) -> Bringing<'a> {
        Bringing {
            ends_at_what_landed: true,
            ..self
        }
    }

    /// A walk of its own onto the same spine, with what this one has left to walk.
    pub(crate) fn over_again(&self) -> Bringing<'a> {
        let spine = self.spine.clone();
        Bringing::onto(self.store.clone(), self.reads, spine, self.left_to_walk)
    }

    pub(crate) fn walk(&mut self, tips: &[Oid]) -> Result<()> {
        let mut left = tips.to_vec();
        while let Some(id) = left.pop() {
            if !self.walked.insert(id) {
                continue;
            }
            if self.is_on_the_spine(&id)? {
                self.ends.insert(id);
                continue;
            }
            let brought_by = self.brought_by(&id)?;
            for by in &brought_by {
                self.met.insert(by.id);
                self.hold_all_beneath(&by.sides_but_one_taken_in(&id))?;
            }
            let has_landed = brought_by.iter().any(|by| by.landed_it);
            if has_landed {
                self.landed.insert(id);
            }
            let is_taken_in = brought_by.iter().any(|by| by.took_it_in);
            let is_an_end = is_taken_in || (has_landed && self.ends_at_what_landed);
            if is_an_end {
                self.ends.insert(id);
                continue;
            }
            left.extend(self.goes_on_from(&id)?);
        }
        Ok(())
    }

    pub(crate) fn new_ones(&self) -> BTreeSet<Oid> {
        let walked = self.walked.iter().copied();
        walked.filter(|id| !self.holds(id)).collect()
    }

    pub(crate) fn holds(&self, walked: &Oid) -> bool {
        self.ends.contains(walked) || self.held.contains(walked)
    }

    pub(crate) fn spine(&self) -> &Placed {
        &self.spine
    }

    pub(crate) fn left_to_walk(&self) -> usize {
        self.left_to_walk
    }

    pub(crate) fn landed(&self) -> &BTreeSet<Oid> {
        &self.landed
    }

    pub(crate) fn made_into_what_it_holds(&self) -> Result<BTreeSet<Oid>> {
        let mut made = BTreeSet::new();
        for id in self.met.union(&self.held) {
            made.extend(self.store.made_of(id)?);
        }
        Ok(made)
    }

    pub(crate) fn squashes_of(&self, new: &BTreeSet<Oid>) -> Result<BTreeSet<Oid>> {
        let mut squashes = BTreeSet::new();
        for id in self.met.union(&self.held) {
            let made = self.store.made_of(id)?;
            if made.iter().any(|made| new.contains(made)) {
                squashes.insert(*id);
            }
        }
        Ok(squashes)
    }

    pub(crate) fn may_go_on_below_the_spine(&self) -> bool {
        self.ended_elsewhere && !self.spine.row.reaches_a_root
    }

    pub(crate) fn parents(&self, id: &Oid) -> Result<Vec<Oid>> {
        self.history.parents(id)
    }

    fn hold_all_beneath(&mut self, sides: &[Oid]) -> Result<()> {
        let mut left = sides.to_vec();
        while let Some(id) = left.pop() {
            if self.held.contains(&id) {
                continue;
            }
            let is_an_end = match sides.contains(&id) {
                true => self.is_on_the_spine(&id)?,
                false => self.is_on_the_spine(&id)? || self.is_taken_in(&id)?,
            };
            if is_an_end {
                self.ends.insert(id);
                continue;
            }
            self.held.insert(id);
            left.extend(self.goes_on_from(&id)?);
        }
        Ok(())
    }

    fn goes_on_from(&mut self, id: &Oid) -> Result<Vec<Oid>> {
        let left = self.left_to_walk.checked_sub(1);
        self.left_to_walk = left.ok_or(Error::CapReached)?;
        let parents = self.history.parents(id)?;
        self.ended_elsewhere |= parents.is_empty();
        let place = self.store.on_spine(id)?;
        let was_placed_after_them = place.is_some_and(|place| place.below.is_some());
        if was_placed_after_them {
            for parent in &parents {
                self.store.placed(*parent)?;
            }
        }
        Ok(parents)
    }

    pub(crate) fn is_on_the_spine(&self, id: &Oid) -> Result<bool> {
        let Some(row) = self.store.on_spine(id)? else {
            return Ok(false);
        };
        if row.depth > self.spine.row.depth {
            return Ok(false);
        }
        Ok(self.store.down_to(self.spine.clone(), row.depth)?.id == *id)
    }

    fn is_taken_in(&self, id: &Oid) -> Result<bool> {
        Ok(self.brought_by(id)?.iter().any(|by| by.took_it_in))
    }

    fn brought_by(&self, id: &Oid) -> Result<Vec<BroughtBy>> {
        let mut of_the_spine = Vec::new();
        for by in self.store.brought_by(id)? {
            if !self.is_on_the_spine(&by)? {
                continue;
            }
            let below = self.store.placed(by)?.below();
            let mut sides = self.history.parents(&by)?;
            sides.retain(|side| Some(*side) != below);
            let is_a_side = sides.contains(id);
            let may_have_landed_it = !is_a_side && self.reads == Reads::ForAMerge;
            of_the_spine.push(BroughtBy {
                id: by,
                sides,
                took_it_in: is_a_side && self.store.is_taken_in_by(id, &by)?,
                landed_it: may_have_landed_it && self.store.has_landed_in(id, &by)?,
            });
        }
        Ok(of_the_spine)
    }
}
