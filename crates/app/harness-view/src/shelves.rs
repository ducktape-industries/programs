//! The day's pieces of work in the order the shelves draw them. A piece that moved leaves its place
//! and takes the one it has now, and no other is looked at.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::Place;

use crate::tokens::HOUR;
use crate::work::{About, Lead, Row, Shelf, Stands};

/// One piece of work: the conversation it is drawn by, how it stands and when it last moved.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Work {
    pub lead: Lead,
    pub stands: Stands,
    pub moved: u64,
    pub since: u64,
    pub shelf: Shelf,
}

/// Whose turn a piece takes on a shelf that goes round: its agent's, in the room it was asked in.
type Turn = Option<(u64, Option<String>)>;

/// Where a piece stands in its turn: the newest first, and of two as new by what they are about.
type At = (Reverse<u64>, About);

impl Work {
    pub(crate) fn row(&self, about: &About) -> Row {
        Row {
            about: about.clone(),
            lead: self.lead.clone(),
            stands: self.stands.clone(),
            since: self.told_since(),
        }
    }

    /// When what its row tells of came to stand so, where the row says how long ago that was.
    fn told_since(&self) -> Option<u64> {
        let is_said = self.stands != Stands::Working;
        let since = match self.stands {
            Stands::Held(_) => self.since,
            _ => self.moved,
        };
        is_said.then_some(since)
    }

    fn turn(&self, about: &About) -> Turn {
        let goes_round = self.shelf == Shelf::Finished;
        goes_round.then(|| {
            let room = match about {
                About::Conversation(_) => self.lead.place.as_ref().map(Place::room),
                About::Resource(_) => None,
            };
            (self.lead.agent, room)
        })
    }

    fn at(&self, about: &About) -> At {
        let newest = match self.shelf {
            Shelf::Working => self.lead.conversation,
            Shelf::Yours => u64::MAX - self.since,
            Shelf::Failing | Shelf::Again | Shelf::Held | Shelf::Finished | Shelf::Waiting => {
                self.moved
            }
        };
        (Reverse(newest), about.clone())
    }

    fn awaits(&self) -> Vec<u64> {
        match &self.stands {
            Stands::Held(hold) => hold.accounts(),
            _ => Vec::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Shelves {
    works: BTreeMap<About, Work>,
    placed: BTreeMap<Shelf, BTreeMap<Turn, BTreeSet<At>>>,
    /// The pieces that wait for each account.
    awaiting: BTreeMap<u64, BTreeSet<About>>,
    finished: BTreeMap<u64, BTreeSet<At>>,
}

fn hour_of(moved: u64) -> u64 {
    moved - moved % HOUR
}

/// The hour whose finished work is told, by when it and the day it is of began.
#[derive(Clone, Copy)]
pub(crate) struct Told {
    pub began: u64,
    pub first: u64,
}

/// The first rows of a shelf, how many it holds, and whether more like them are left.
pub(crate) struct Top<'a> {
    pub shelf: Shelf,
    pub works: Vec<(&'a About, &'a Work)>,
    pub count: usize,
    pub more: bool,
}

impl Shelves {
    pub(crate) fn get(&self, about: &About) -> Option<(&About, &Work)> {
        self.works.get_key_value(about)
    }

    /// The accounts a piece waits for.
    pub(crate) fn awaited(&self) -> impl Iterator<Item = u64> {
        self.awaiting.keys().copied()
    }

    pub(crate) fn awaiting(&self, account: u64) -> impl Iterator<Item = &About> {
        self.awaiting.get(&account).into_iter().flatten()
    }

    /// Puts the piece where it stands now, or takes it off.
    pub(crate) fn put(&mut self, about: About, work: Option<Work>) {
        if self.works.get(&about) == work.as_ref() {
            return;
        }
        if let Some(work) = self.works.remove(&about) {
            self.take(&about, &work);
        }
        let Some(work) = work else {
            return;
        };
        let turns = self.placed.entry(work.shelf).or_default();
        let turn = turns.entry(work.turn(&about)).or_default();
        turn.insert(work.at(&about));
        for account in work.awaits() {
            let awaiting = self.awaiting.entry(account).or_default();
            awaiting.insert(about.clone());
        }
        if work.shelf == Shelf::Finished {
            let hour = self.finished.entry(hour_of(work.moved)).or_default();
            hour.insert(work.at(&about));
        }
        self.works.insert(about, work);
    }

    fn take(&mut self, about: &About, work: &Work) {
        if let Some(turns) = self.placed.get_mut(&work.shelf) {
            leave(turns, &work.turn(about), &work.at(about));
            if turns.is_empty() {
                self.placed.remove(&work.shelf);
            }
        }
        for account in work.awaits() {
            leave(&mut self.awaiting, &account, about);
        }
        if work.shelf == Shelf::Finished {
            leave(&mut self.finished, &hour_of(work.moved), &work.at(about));
        }
    }

    pub(crate) fn finished_in(&self, began: u64, first: u64) -> usize {
        self.of_the_hour(began, first).count()
    }

    fn of_the_hour(&self, began: u64, first: u64) -> impl Iterator<Item = &At> {
        let from = match began <= first {
            true => 0,
            false => began,
        };
        let hours = self.finished.range(from..=began).rev();
        hours.flat_map(|(_, finished)| finished)
    }

    pub(crate) fn top(
        &self,
        rows: impl Fn(Shelf) -> usize,
        hour: Option<Told>,
    ) -> impl Iterator<Item = Top<'_>> {
        self.placed.iter().map(move |(shelf, turns)| {
            let rows = rows(*shelf);
            let held: usize = turns.values().map(BTreeSet::len).sum();
            if let Some(Told { began, first }) = hour.filter(|_| *shelf == Shelf::Finished) {
                let finished = self.of_the_hour(began, first);
                let mut works = finished.filter_map(|(_, about)| self.get(about));
                return Top {
                    shelf: *shelf,
                    works: works.by_ref().take(rows).collect(),
                    count: held,
                    more: works.next().is_some(),
                };
            }
            let mut turns: Vec<_> = turns.values().map(BTreeSet::iter).collect();
            let mut works = Vec::new();
            while works.len() < rows.min(held) {
                let mut round: Vec<&At> = turns.iter_mut().filter_map(Iterator::next).collect();
                round.sort();
                works.extend(round.iter().filter_map(|(_, about)| self.get(about)));
            }
            works.truncate(rows);
            Top {
                shelf: *shelf,
                works,
                count: held,
                more: held > rows,
            }
        })
    }
}

pub(crate) fn leave<K: Ord, V: Ord>(places: &mut BTreeMap<K, BTreeSet<V>>, place: &K, of_it: &V) {
    let Some(held) = places.get_mut(place) else {
        return;
    };
    held.remove(of_it);
    if held.is_empty() {
        places.remove(place);
    }
}
