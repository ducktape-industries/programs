//! What a node works out off chain from what each object not settled yet names: the objects some
//! roots reach that no roots before them did, each after all it names, stopping at what is settled.
use std::collections::{BTreeMap, BTreeSet};

use gitcore::Oid;

pub struct Reach {
    unsettled: BTreeMap<Oid, Vec<Oid>>,
    reached: BTreeSet<Oid>,
}

enum Step {
    Into(Oid),
    OutOf(Oid),
}

impl Reach {
    pub fn over(unsettled: BTreeMap<Oid, Vec<Oid>>) -> Reach {
        Reach {
            unsettled,
            reached: BTreeSet::new(),
        }
    }

    pub fn from(&mut self, roots: impl IntoIterator<Item = Oid>) -> Vec<Oid> {
        let mut path: Vec<Step> = roots.into_iter().map(Step::Into).collect();
        let mut found = Vec::new();
        while let Some(step) = path.pop() {
            let oid = match step {
                Step::Into(oid) => oid,
                Step::OutOf(oid) => {
                    found.push(oid);
                    continue;
                }
            };
            let Some(named) = self.unsettled.get(&oid) else {
                continue;
            };
            let is_first = self.reached.insert(oid);
            if is_first {
                path.push(Step::OutOf(oid));
                path.extend(named.iter().copied().map(Step::Into));
            }
        }
        found
    }

    pub fn the_rest(mut self) -> Vec<Oid> {
        let left: Vec<Oid> = self.unsettled.keys().copied().collect();
        self.from(left)
    }

    pub fn has_landed(&self, oid: &Oid) -> bool {
        let is_settled = !self.unsettled.contains_key(oid);
        is_settled || self.reached.contains(oid)
    }
}

#[cfg(test)]
mod tests;
