//! The objects drawn, in order and cut into runs of neighbours; one a pan leaves behind stays until
//! as many again are out of sight. A run keeps the number of its last change, one of all boards.
use sketch_contract::Area;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where an object stands among those drawn: its layer, then its number.
pub type Rank = (i64, u64);

const BOTTOM: Rank = (i64::MIN, 0);

static NEXT_CHANGE: AtomicU64 = AtomicU64::new(1);

pub fn next_change() -> u64 {
    NEXT_CHANGE.fetch_add(1, Ordering::Relaxed)
}

fn is_first_of_a_run(id: u64) -> bool {
    id.wrapping_mul(0x9E37_79B9_7F4A_7C15).leading_zeros() >= 6
}

#[derive(Default)]
pub struct Laid {
    pub over: Option<Area>,
    pub scale: f32,
    ranks: BTreeMap<u64, Rank>,
    drawn: BTreeSet<Rank>,
    runs: BTreeMap<Rank, u64>,
    last_change: u64,
}

impl Laid {
    pub fn last_change(&self) -> u64 {
        self.last_change
    }
    pub fn holds(&self, id: u64) -> bool {
        self.ranks.contains_key(&id)
    }
    pub fn runs(&self) -> impl Iterator<Item = (Rank, u64)> {
        self.runs.iter().map(|(first, change)| (*first, *change))
    }
    pub fn run_of(&self, id: u64) -> Option<Rank> {
        let rank = self.ranks.get(&id)?;
        let (first, _) = self.runs.range(..=*rank).next_back()?;
        Some(*first)
    }
    pub fn run(&self, first: Rank) -> impl Iterator<Item = u64> {
        let mut after = self.runs.range((Bound::Excluded(first), Bound::Unbounded));
        let end = after
            .next()
            .map_or(Bound::Unbounded, |(next, _)| Bound::Excluded(*next));
        let run = self.drawn.range((Bound::Included(first), end));
        run.map(|(_, id)| *id)
    }
    pub fn put(&mut self, id: u64, rank: Option<Rank>) {
        let was = self.ranks.get(&id).copied();
        let moves = was != rank;
        if let Some(was) = was.filter(|_| moves) {
            self.ranks.remove(&id);
            self.drawn.remove(&was);
            self.runs.remove(&was);
            self.change(was);
        }
        let Some(rank) = rank else {
            return;
        };
        self.change(rank);
        if moves {
            self.ranks.insert(id, rank);
            self.drawn.insert(rank);
            if is_first_of_a_run(id) {
                self.runs.insert(rank, self.last_change);
            }
        }
    }
    pub fn lay(&mut self, over: Area, scale: f32, shown: &BTreeSet<Rank>) {
        let is_zoomed = self.scale != scale;
        self.over = Some(over);
        self.scale = scale;
        let come: Vec<Rank> = shown.difference(&self.drawn).copied().collect();
        for rank in come {
            self.put(rank.1, Some(rank));
        }
        let is_mostly_past = self.drawn.len() > 2 * shown.len();
        if is_zoomed | is_mostly_past {
            let gone: Vec<Rank> = self.drawn.difference(shown).copied().collect();
            for (_, id) in gone {
                self.put(id, None);
            }
        }
    }
    fn change(&mut self, rank: Rank) {
        self.last_change = next_change();
        let run = self.runs.range_mut(..=rank).next_back();
        match run {
            Some((_, change)) => *change = self.last_change,
            None => {
                self.runs.insert(BOTTOM, self.last_change);
            }
        }
    }
}
