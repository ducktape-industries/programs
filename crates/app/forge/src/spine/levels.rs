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

impl LeftIn {
    fn of(commits: BTreeSet<Oid>, levels: Vec<Level>) -> LeftIn {
        let mut steps = BTreeMap::new();
        let mut held_below = 0;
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
        let mut others = tips.to_vec();
        let mut levels = Vec::new();
        loop {
            let mut onto = Bringing::onto(self.store.clone(), self.reads, longest.clone(), walk);
            onto.walk(&others)?;
            let new = onto.new_ones();
            let mut stood_on = self.stood_on(&onto, &new, &others)?;
            if self.reads == Reads::ForAMerge {
                stood_on.extend(self.stood_on_through_squashes(&mut onto, &new)?);
                if levels.is_empty() {
                    stood_on.extend(self.deepest_twins(&onto, &new)?);
                }
            }
            if onto.may_go_on_below_the_spine() {
                return Ok(None);
            }
            stood_on.remove(&longest.id);
            left_in.extend(new.iter().chain(&stood_on));
            let beside_it = new.len() as u64;
            let (on_its_spine, elsewhere) = self.deepest_first(&onto, &stood_on)?;
            let is_one_line = elsewhere.is_empty();
            let every_one = on_its_spine.iter().chain(&elsewhere);
            others = every_one.clone().map(|placed| placed.id).collect();
            let next = every_one.cloned().fold(None, Placed::longer);
            let Some(next) = next.filter(|_| !is_one_line) else {
                levels.extend(down_one_line(longest, beside_it, on_its_spine));
                return Ok(Some(LeftIn::of(left_in, levels)));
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
            walk = onto.left_to_walk();
        }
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

    fn stood_on_through_squashes(
        &self,
        onto: &mut Bringing<'a>,
        new: &BTreeSet<Oid>,
    ) -> Result<BTreeSet<Oid>> {
        let mut stood_on = onto.squashes_of(new)?;
        for id in new {
            stood_on.extend(self.held_of_what_made(onto, id)?);
        }
        Ok(stood_on)
    }

    fn held_of_what_made(&self, onto: &mut Bringing<'a>, id: &Oid) -> Result<BTreeSet<Oid>> {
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

fn down_one_line(longest: Placed, beside_it: u64, line: Vec<Placed>) -> Vec<Level> {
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
