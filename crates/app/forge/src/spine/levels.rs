//! What histories share, read a level at a time. The longest of them goes on at the commits of it that the others
//! stand on. Those are histories too and are read the same way one level down, until they lie on one line. So no
//! walk goes down the longest one, however often it took the others in.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use gitcore::{Oid, Result};

use super::{Placed, Reads, Shortened};
use crate::bringing::Bringing;
use crate::objects::oid_of;

/// The commits that stay, and how each goes on whose own way down is left out.
pub(super) struct LeftIn {
    pub commits: BTreeSet<Oid>,
    pub steps: BTreeMap<Oid, Step>,
}

/// What stands in for a commit's parents, and by git's own links how many commits that leaves out.
pub(super) struct Step {
    pub stands_on: Vec<Oid>,
    pub left_out: u64,
}

/// The longest history of a level, how many commits the others there hold beside it, and what they stand on of it.
struct Level {
    longest: Placed,
    beside_it: u64,
    stood_on: Vec<Oid>,
}

/// What the other histories of a level hold beside the longest one, and what of that one they led to: what they
/// share with it, the squashes there of what is new, and the deepest commit there with a tree of theirs.
/// `through` walked what the new ones were made from.
struct Found<'a> {
    onto: Bringing<'a>,
    through: Bringing<'a>,
    new: BTreeSet<Oid>,
    shared: BTreeSet<Oid>,
    squashes: BTreeSet<Oid>,
    twins: BTreeSet<Oid>,
}

impl Found<'_> {
    fn every_one(&self) -> BTreeSet<Oid> {
        &(&self.shared | &self.squashes) | &self.twins
    }

    fn is_all_known(&self) -> bool {
        let walks = [&self.onto, &self.through];
        !walks.iter().any(|walk| walk.may_go_on_below_the_spine())
    }

    /// A walk that ended at what landed passed over all beneath it. A new commit, or one that a new one was made
    /// from, may lie there where a squash of the longest history was made from it too.
    fn may_have_passed_over_some(&self) -> bool {
        let led_to_others = !self.squashes.is_empty() || !self.through.landed().is_empty();
        led_to_others && !self.onto.landed().is_empty()
    }
}

impl LeftIn {
    /// Nothing asked of two sides with one base goes beneath it, so what they stand on there ends their history.
    fn down_to_one_base(
        commits: BTreeSet<Oid>,
        longest: Placed,
        base: Placed,
        beneath: &BTreeSet<Oid>,
    ) -> LeftIn {
        let line = (base.id != longest.id).then_some(base);
        let mut levels = down_one_line(longest, 0, line);
        if let Some(base) = levels.last_mut() {
            base.stood_on.extend(beneath);
        }
        LeftIn::of(commits, levels, beneath)
    }

    fn of(commits: BTreeSet<Oid>, levels: Vec<Level>, ends: &BTreeSet<Oid>) -> LeftIn {
        let mut steps = BTreeMap::new();
        for end in ends {
            let step = Step {
                stands_on: Vec::new(),
                left_out: 0,
            };
            steps.insert(*end, step);
        }
        let mut held_below = ends.len() as u64;
        for level in levels.into_iter().rev() {
            let holds = level.longest.row.holds;
            let step = Step {
                stands_on: level.stood_on,
                left_out: holds.saturating_sub(1 + held_below),
            };
            steps.insert(level.longest.id, step);
            held_below = holds + level.beside_it;
        }
        LeftIn { commits, steps }
    }
}

impl<'a> Shortened<'a> {
    pub(super) fn shared_by(
        &self,
        tips: &[Oid],
        mut longest: Placed,
        mut walk: usize,
    ) -> Result<Option<LeftIn>> {
        let mut left_in: BTreeSet<Oid> = tips.iter().copied().chain([longest.id]).collect();
        let mut others: Vec<Oid> = left_in.iter().copied().collect();
        others.retain(|id| *id != longest.id);
        let mut levels = Vec::new();
        loop {
            let is_the_first = levels.is_empty();
            let Some(found) = self.found_on(&longest, &others, is_the_first, walk)? else {
                return Ok(None);
            };
            let mut stood_on = found.every_one();
            stood_on.remove(&longest.id);
            left_in.extend(found.new.iter().chain(&stood_on));
            let are_two_sides = is_the_first && others.len() == 1;
            let one_base = match are_two_sides {
                true => self.one_base(&longest, &found)?,
                false => None,
            };
            if let Some(base) = one_base {
                stood_on.remove(&base.id);
                return Ok(Some(LeftIn::down_to_one_base(
                    left_in, longest, base, &stood_on,
                )));
            }
            let beside_it = found.new.len() as u64;
            let (on_its_spine, elsewhere) = self.deepest_first(&found.onto, &stood_on)?;
            let is_one_line = elsewhere.is_empty();
            let every_one = on_its_spine.iter().chain(&elsewhere);
            others = every_one.clone().map(|placed| placed.id).collect();
            let next = every_one.cloned().fold(None, Placed::longer);
            let Some(next) = next.filter(|_| !is_one_line) else {
                levels.extend(down_one_line(longest, beside_it, on_its_spine));
                return Ok(Some(LeftIn::of(left_in, levels, &BTreeSet::new())));
            };
            if !self.are_counted_alike(&longest, &next)? {
                return Ok(None);
            }
            levels.push(Level {
                longest,
                beside_it,
                stood_on: others.clone(),
            });
            others.retain(|id| *id != next.id);
            longest = next;
            walk = found.through.left_to_walk();
        }
    }

    fn found_on(
        &self,
        longest: &Placed,
        others: &[Oid],
        is_the_first: bool,
        walk: usize,
    ) -> Result<Option<Found<'a>>> {
        let onto = Bringing::onto(self.store.clone(), self.reads, longest.clone(), walk);
        let mut found = self.found_by(onto.that_ends_at_what_landed(), others)?;
        if found.may_have_passed_over_some() {
            found = self.found_by(found.through.over_again(), others)?;
        }
        let asks_for_twins = is_the_first && self.reads == Reads::ForAMerge;
        if asks_for_twins {
            found.twins = self.deepest_twins(&found.onto, &found.new)?;
        }
        Ok(Some(found).filter(Found::is_all_known))
    }

    fn found_by(&self, mut onto: Bringing<'a>, others: &[Oid]) -> Result<Found<'a>> {
        onto.walk(others)?;
        let mut through = onto.over_again();
        let new = onto.new_ones();
        let mut shared = self.stood_on(&onto, &new, others)?;
        let mut squashes = BTreeSet::new();
        if self.reads == Reads::ForAMerge {
            for id in &new {
                shared.extend(self.held_of_what_made(&mut through, id)?);
            }
            squashes = onto.squashes_of(&new)?;
        }
        Ok(Found {
            onto,
            through,
            new,
            shared,
            squashes,
            twins: BTreeSet::new(),
        })
    }

    /// The shared commit that holds the most, where it holds every other one that was found. A squash made from
    /// new commits is none by itself: it leads on to what they stand on.
    fn one_base(&self, longest: &Placed, found: &Found<'a>) -> Result<Option<Placed>> {
        if found.shared.contains(&longest.id) {
            return Ok(Some(longest.clone()));
        }
        if found.squashes.contains(&longest.id) {
            return Ok(None);
        }
        let mut base = None;
        for id in &found.shared {
            base = Placed::longer(base, self.store.placed(*id)?);
        }
        let Some(base) = base else {
            return Ok(None);
        };
        let mut others: Vec<Oid> = found.every_one().into_iter().collect();
        others.retain(|id| ![base.id, longest.id].contains(id));
        let walk = found.through.left_to_walk();
        let onto = Bringing::onto(self.store.clone(), self.reads, base.clone(), walk);
        let mut onto = onto.that_ends_at_what_landed();
        onto.walk(&others)?;
        let holds_the_others = onto.new_ones().is_empty() && !onto.may_go_on_below_the_spine();
        let is_the_one = holds_the_others && self.are_counted_alike(longest, &base)?;
        Ok(Some(base).filter(|_| is_the_one))
    }

    fn stood_on(
        &self,
        onto: &Bringing<'a>,
        new: &BTreeSet<Oid>,
        others: &[Oid],
    ) -> Result<BTreeSet<Oid>> {
        let mut stood_on: BTreeSet<Oid> = others.iter().copied().collect();
        for id in new {
            stood_on.extend(self.parents(id)?);
        }
        stood_on.retain(|id| onto.holds(id));
        Ok(stood_on)
    }

    fn held_of_what_made(&self, onto: &mut Bringing<'a>, id: &Oid) -> Result<BTreeSet<Oid>> {
        let begins_its_history = self.parents(id)?.is_empty();
        if begins_its_history {
            return Ok(BTreeSet::new());
        }
        let mut lowest = Vec::new();
        for first in self.first_it_was_made_from(id)? {
            lowest.push(self.store.first_off_the_line_of(id, first)?);
        }
        onto.walk(&lowest)?;
        let may_hold_some = lowest.iter().any(|id| onto.holds(id));
        if !may_hold_some {
            return Ok(BTreeSet::new());
        }
        let made = self.made_from(id)?;
        onto.walk(&made)?;
        let mut held: BTreeSet<Oid> = made.into_iter().filter(|id| onto.holds(id)).collect();
        for id in held.clone() {
            for parent in self.parents(&id)? {
                held.remove(&parent);
            }
        }
        Ok(held)
    }

    fn first_it_was_made_from(&self, id: &Oid) -> Result<Vec<Oid>> {
        let made = self.store.made_of(id)?;
        if made.is_empty() {
            return Ok(made);
        }
        let place = self.store.on_spine(id)?;
        let names_the_first = place.filter(|place| place.below.is_some());
        let first = match names_the_first {
            Some(place) => place.brought.iter().map(oid_of).collect(),
            None => made,
        };
        self.held_of(first)
    }

    fn deepest_twins(&self, onto: &Bringing<'a>, new: &BTreeSet<Oid>) -> Result<BTreeSet<Oid>> {
        let mut trees = BTreeSet::new();
        for id in new {
            trees.insert(self.commit(id)?.tree);
        }
        let mut twins = BTreeSet::new();
        for tree in &trees {
            twins.extend(self.deepest_with(onto, tree)?);
        }
        Ok(twins)
    }

    fn deepest_with(&self, onto: &Bringing<'a>, tree: &Oid) -> Result<Option<Oid>> {
        let mut under = (onto.spine().row.depth + 1, Vec::new());
        loop {
            let twins = self.store.placed_with(tree, &under)?;
            for (_, twin) in &twins {
                let twin = Oid::from_bytes(tree.hash(), twin)?;
                if onto.is_on_the_spine(&twin)? {
                    return Ok(Some(twin));
                }
            }
            let Some(last) = twins.last() else {
                return Ok(None);
            };
            under = last.clone();
        }
    }

    fn deepest_first(
        &self,
        onto: &Bringing<'a>,
        stood_on: &BTreeSet<Oid>,
    ) -> Result<(Vec<Placed>, Vec<Placed>)> {
        let mut on_its_spine = Vec::new();
        let mut elsewhere = Vec::new();
        for id in stood_on {
            let placed = self.store.placed(*id)?;
            match onto.is_on_the_spine(id)? {
                true => on_its_spine.push(placed),
                false => elsewhere.push(placed),
            }
        }
        on_its_spine.sort_by_key(|placed| Reverse(placed.row.depth));
        elsewhere.sort_by_key(|placed| Reverse(placed.row.holds));
        Ok((on_its_spine, elsewhere))
    }

    fn are_counted_alike(&self, one: &Placed, other: &Placed) -> Result<bool> {
        let both_reach_a_root = one.row.reaches_a_root && other.row.reaches_a_root;
        Ok(both_reach_a_root || self.store.meet(one, other)?.is_some())
    }
}

fn down_one_line(
    longest: Placed,
    beside_it: u64,
    line: impl IntoIterator<Item = Placed>,
) -> Vec<Level> {
    let mut levels = vec![Level {
        longest,
        beside_it,
        stood_on: Vec::new(),
    }];
    for next in line {
        if let Some(above) = levels.last_mut() {
            above.stood_on.push(next.id);
        }
        levels.push(Level {
            longest: next,
            beside_it: 0,
            stood_on: Vec::new(),
        });
    }
    levels
}
