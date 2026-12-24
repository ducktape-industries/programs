//! The walk a node runs off chain for a collection: every root it read, then each object those
//! reach a batch at a time (resumed from the batches it kept), which of the objects forge holds
//! none of them reaches, and whether a round of its steps ends the pass or goes on.
use std::collections::BTreeSet;

use gitcore::Oid;

#[derive(Default)]
pub struct Reach {
    kept: BTreeSet<Oid>,
    pending: Vec<Oid>,
}

impl Reach {
    pub fn keep(&mut self, oid: Oid) {
        if self.kept.insert(oid) {
            self.pending.push(oid);
        }
    }

    pub fn next(&mut self, limit: usize) -> Vec<Oid> {
        let at = self.pending.len().saturating_sub(limit);
        self.pending.split_off(at)
    }

    // Puts back the objects of a batch the answer did not come to.
    pub fn again(&mut self, rest: impl IntoIterator<Item = Oid>) {
        self.pending.extend(rest);
    }

    pub fn resumed(walks: impl IntoIterator<Item = (Vec<Oid>, Vec<Oid>)>) -> Reach {
        let mut kept = BTreeSet::new();
        let mut asked = BTreeSet::new();
        for (batch, children) in walks {
            asked.extend(batch.iter().copied());
            kept.extend(batch);
            kept.extend(children);
        }
        let pending = kept.difference(&asked).copied().collect();
        Reach { kept, pending }
    }

    pub fn found(&mut self, children: impl IntoIterator<Item = Oid>) {
        for child in children {
            self.keep(child);
        }
    }

    pub fn reaches(&self, oid: &Oid) -> bool {
        self.kept.contains(oid)
    }

    pub fn walked(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn unreached<'a>(&self, held: impl IntoIterator<Item = &'a Oid>) -> Vec<Oid> {
        held.into_iter()
            .filter(|oid| !self.reaches(oid))
            .copied()
            .collect()
    }
}

pub enum Next {
    Done,
    Again,
}

pub struct Round {
    pub open: bool,
    pub stale: bool,
    pub cleared: bool,
}

impl Round {
    pub fn next<E>(&self, stepped: Result<(), E>) -> Result<Next, E> {
        match stepped {
            _ if !self.open => Ok(Next::Done),
            Err(_) if self.stale => Ok(Next::Again),
            Err(refused) => Err(refused),
            Ok(()) if self.stale || self.cleared => Ok(Next::Again),
            Ok(()) => Ok(Next::Done),
        }
    }
}

#[cfg(test)]
mod tests;
