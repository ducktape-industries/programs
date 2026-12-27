//! How far branches stand from one head: one walk down all their histories, each commit carrying
//! which branches reach it, so a branch more costs its own commits and not the head's again.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use gitcore::walk::ReadOnce;
use gitcore::{Error, Kind, Link, Objects, Oid, Result};

// One walk tells its branches apart by a bit each.
pub(crate) const TOGETHER: usize = u128::BITS as usize;

// A branch against the head: the commits it alone reaches, those the head alone reaches, and the
// last both do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Apart {
    pub ahead: u64,
    pub behind: u64,
    pub base: Option<Oid>,
}

// What reaches a commit: the head, the branches, and those of them that do through a commit the head
// reaches too.
#[derive(Clone, Copy, Default, PartialEq)]
struct Reached {
    head: bool,
    from: u128,
    below: u128,
}

impl Reached {
    fn with(self, more: Reached) -> Reached {
        Reached {
            head: self.head | more.head,
            from: self.from | more.from,
            below: self.below | more.below,
        }
    }

    fn passed_on(self) -> Reached {
        Reached {
            below: if self.head { self.from } else { 0 },
            ..self
        }
    }

    // Whether it is a commit some of `asked` hold and the head does not.
    fn ahead(self, asked: u128) -> bool {
        !self.head & (self.from & asked != 0)
    }

    // Whether it is a commit the head holds and some of `asked` do not.
    fn behind(self, asked: u128) -> bool {
        self.head & (!self.from & asked != 0)
    }

    // The branches of `asked` whose history may still part from the head's at or below it.
    fn parting(self, asked: u128) -> u128 {
        asked & if self.head { !self.below } else { self.from }
    }
}

struct Walk<S, L> {
    store: ReadOnce<S>,
    commits_left_out_below: L,
    cap: usize,
    asked: u128,
    reached: BTreeMap<Oid, Reached>,
    queue: BinaryHeap<(i64, Reverse<Oid>, bool)>,
    parting: usize,
    ahead: usize,
    behind: usize,
}

// Each branch of `from`, in order, against `head`: `None` for one more than `cap` commits ahead or
// behind, or further than the store reads. The answer ends early where the branches are more than
// `cap` commits ahead together.
pub(crate) fn apart<S: Objects, L: Fn(&Oid) -> u64>(
    store: S,
    commits_left_out_below: L,
    head: Oid,
    from: &[Oid],
    cap: usize,
) -> Result<Vec<Option<Apart>>> {
    let from = &from[..from.len().min(TOGETHER)];
    let mut walk = Walk {
        store: ReadOnce::of(store),
        commits_left_out_below,
        cap,
        asked: first(from.len()),
        reached: BTreeMap::new(),
        queue: BinaryHeap::new(),
        parting: 0,
        ahead: 0,
        behind: 0,
    };
    let reached = Reached {
        head: true,
        ..Reached::default()
    };
    walk.start(head, reached)?;
    for (at, tip) in from.iter().enumerate() {
        let reached = Reached {
            from: 1 << at,
            ..Reached::default()
        };
        walk.start(*tip, reached)?;
    }
    let unmet = walk.run()?;
    Ok(walk.counted(unmet))
}

impl<S: Objects, L: Fn(&Oid) -> u64> Walk<S, L> {
    fn start(&mut self, tip: Oid, reached: Reached) -> Result<()> {
        let Some(Link::Commit(commit)) = self.store.link(&tip)? else {
            return Err(Error::MissingObject(tip));
        };
        self.mark(tip, commit.time, reached);
        Ok(())
    }

    fn mark(&mut self, id: Oid, time: i64, more: Reached) {
        let known = self.reached.get(&id).copied().unwrap_or_default();
        let reached = known.with(more);
        if reached == known {
            return;
        }
        self.reached.insert(id, reached);
        self.ahead += usize::from(reached.ahead(self.asked));
        self.ahead -= usize::from(known.ahead(self.asked));
        self.behind += usize::from(reached.behind(self.asked));
        self.behind -= usize::from(known.behind(self.asked));
        let parting = reached.parting(self.asked) != 0;
        self.parting += usize::from(parting);
        self.queue.push((time, Reverse(id), parting));
    }

    // Down from the newest until no history parts any more, through the commits of the second the last
    // one parted in, then once more over what was reached, for what a late commit passes on. Answers
    // the branches the walk was too short for.
    fn run(&mut self) -> Result<u128> {
        let mut unmet = None;
        let mut parted = None;
        while let Some((time, Reverse(id), parting)) = self.queue.pop() {
            let on = unmet.is_none() & ((self.parting > 0) | (parted == Some(time)));
            self.parting -= usize::from(parting);
            parted = if parting { Some(time) } else { parted };
            let reached = self.reached.get(&id).copied().unwrap_or_default();
            let wanted = reached.head | reached.ahead(self.asked);
            if !wanted {
                continue;
            }
            let parents = match self.parents(&id) {
                Err(Error::CapReached) => {
                    let short = self.unmet() | reached.parting(self.asked);
                    return Ok(unmet.unwrap_or(short));
                }
                read => read?,
            };
            for (parent, time) in parents {
                let known = self.reached.contains_key(&parent);
                if on | known {
                    self.mark(parent, time, reached.passed_on());
                }
            }
            if unmet.is_none() {
                self.narrow();
                let short = self.ahead.max(self.behind) > self.cap;
                unmet = short.then(|| self.unmet());
            }
        }
        Ok(unmet.unwrap_or(0))
    }

    // A commit whose parents are not all held is a shallow boundary: it has none.
    fn parents(&self, id: &Oid) -> Result<Vec<(Oid, i64)>> {
        let Some(Link::Commit(commit)) = self.store.link(id)? else {
            return Err(Error::MissingObject(*id));
        };
        let mut parents = Vec::with_capacity(commit.parents.len());
        for parent in commit.parents {
            match self.store.link(&parent)? {
                Some(Link::Commit(link)) => parents.push((parent, link.time)),
                Some(_) => {
                    return Err(Error::WrongKind {
                        id: parent,
                        expected: Kind::Commit,
                    });
                }
                None => return Ok(Vec::new()),
            }
        }
        Ok(parents)
    }

    // Leaves the later half of the branches to another question while those asked hold more commits of
    // their own than one walk takes.
    fn narrow(&mut self) {
        while self.ahead > self.cap {
            let asked = self.asked.count_ones() as usize;
            if asked == 1 {
                return;
            }
            self.asked = first(asked.div_ceil(2));
            let reached = self.reached.values();
            self.ahead = reached.clone().filter(|at| at.ahead(self.asked)).count();
            self.behind = reached.filter(|at| at.behind(self.asked)).count();
        }
    }

    fn unmet(&self) -> u128 {
        let queued = self.queue.iter();
        let reached = queued.filter_map(|(_, Reverse(id), _)| self.reached.get(id));
        reached.fold(0, |unmet, at| unmet | at.parting(self.asked))
    }

    fn counted(&self, unmet: u128) -> Vec<Option<Apart>> {
        let mut counted = vec![Apart::default(); self.asked.count_ones() as usize];
        for (id, reached) in &self.reached {
            let commits = 1 + (self.commits_left_out_below)(id);
            if !reached.head {
                each(self.asked & reached.from).for_each(|at| counted[at].ahead += commits);
                continue;
            }
            each(self.asked & !reached.from).for_each(|at| counted[at].behind += commits);
            for at in each(self.asked & reached.from & !reached.below) {
                counted[at].base.get_or_insert(*id);
            }
        }
        let met = |at: usize| unmet & (1 << at) == 0;
        let counted = counted.into_iter().enumerate();
        counted
            .map(|(at, apart)| met(at).then_some(apart))
            .collect()
    }
}

fn first(branches: usize) -> u128 {
    match branches {
        0 => 0,
        _ => u128::MAX >> (TOGETHER - branches),
    }
}

fn each(mut branches: u128) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let next = (branches != 0).then(|| branches.trailing_zeros() as usize);
        branches &= branches.wrapping_sub(1);
        next
    })
}

#[cfg(test)]
mod tests;
