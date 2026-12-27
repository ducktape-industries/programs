//! Every branch counted as its two histories hold it, whatever other branches the walk carries and
//! however many commits share a second; a walk's reads grow with the commits, not with the branches
//! times them.
use std::cell::Cell;
use std::collections::BTreeSet;

use gitcore::{CommitLink, Hash, Link, Object, Objects, Oid, Result};

use super::{Apart, TOGETHER, apart};

// Commits by number, each with its parents and its second.
struct History {
    commits: Vec<(Vec<usize>, i64)>,
    read: Cell<usize>,
}

fn id(at: usize) -> Oid {
    let mut bytes = [0; 20];
    bytes[..8].copy_from_slice(
        &(at as u64)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .to_be_bytes(),
    );
    bytes[12..].copy_from_slice(&(at as u64).to_be_bytes());
    Oid::from_bytes(Hash::Sha1, &bytes).unwrap()
}

fn at(id: &Oid) -> usize {
    u64::from_be_bytes(id.as_bytes()[12..].try_into().unwrap()) as usize
}

impl Objects for History {
    fn get(&self, _: &Oid) -> Result<Option<Object>> {
        panic!("a walk reads links alone");
    }

    fn has(&self, _: &Oid) -> Result<bool> {
        panic!("a walk reads links alone");
    }

    fn link(&self, id: &Oid) -> Result<Option<Link>> {
        self.read.set(self.read.get() + 1);
        Ok(self.commits.get(at(id)).map(|(parents, time)| {
            Link::Commit(CommitLink {
                tree: *id,
                parents: parents.iter().map(|parent| self::id(*parent)).collect(),
                time: *time,
            })
        }))
    }
}

impl History {
    fn of(commits: Vec<(Vec<usize>, i64)>) -> History {
        History {
            commits,
            read: Cell::new(0),
        }
    }

    fn holds(&self, tip: usize) -> BTreeSet<usize> {
        let mut held = BTreeSet::new();
        let mut left = vec![tip];
        while let Some(at) = left.pop() {
            if held.insert(at) {
                left.extend(&self.commits[at].0);
            }
        }
        held
    }

    // What the two histories say, counted whole.
    fn told(&self, head: usize, from: usize) -> Apart {
        let (head, from) = (self.holds(head), self.holds(from));
        let both: BTreeSet<usize> = head.intersection(&from).copied().collect();
        let below = |at: &usize| {
            let mut above = both.iter().filter(|above| *above != at);
            above.any(|above| self.holds(*above).contains(at))
        };
        let newest = both.iter().copied().filter(|at| !below(at));
        Apart {
            ahead: from.difference(&head).count() as u64,
            behind: head.difference(&from).count() as u64,
            base: newest.map(id).min(),
        }
    }

    fn walked(&self, head: usize, from: &[usize], cap: usize) -> Vec<Option<Apart>> {
        let from: Vec<Oid> = from.iter().map(|at| id(*at)).collect();
        apart(self, |_| 0, id(head), &from, cap).unwrap()
    }
}

// A head of `behind` commits past the first, and `branches` of one commit each on the first.
fn left_behind(behind: usize, branches: usize) -> History {
    let line = (0..=behind).map(|at| (at.checked_sub(1).into_iter().collect(), at as i64));
    let after = (behind + 1) as i64;
    let aside = (0..branches).map(|at| (vec![0], after + at as i64));
    History::of(line.chain(aside).collect())
}

#[test]
fn a_walk_of_many_branches_reads_each_commit_once() {
    let (behind, branches) = (500, 100);
    let history = left_behind(behind, branches);
    let from: Vec<usize> = (behind + 1..=behind + branches).collect();
    let told = history.told(behind, from[0]);
    assert_eq!((told.ahead, told.behind), (1, behind as u64));
    let walked = history.walked(behind, &from, 1_000);
    assert_eq!(walked, vec![Some(told); branches]);
    assert_eq!(history.read.get(), behind + 1 + branches);
}

// Merges, roots of their own and commits of one second, drawn from a fixed sequence.
#[test]
fn every_branch_is_counted_as_its_history_holds_it() {
    let mut state = 7u64;
    let mut draw = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) as usize % below
    };
    for _ in 0..400 {
        let mut time = 0;
        let commits: Vec<(Vec<usize>, i64)> = (0..5 + draw(30))
            .map(|at| {
                time += draw(2) as i64;
                let near = at.min(6);
                let wanted = [0, 1, 1, 1, 1, 2, 2, 3][draw(8)].min(near);
                let parents: BTreeSet<usize> = (0..wanted).map(|_| at - 1 - draw(near)).collect();
                (parents.into_iter().collect(), time)
            })
            .collect();
        let history = History::of(commits);
        let commits = history.commits.len();
        let head = draw(commits);
        let from: Vec<usize> = (0..1 + draw(8)).map(|_| draw(commits)).collect();
        let told: Vec<Option<Apart>> = from
            .iter()
            .map(|from| Some(history.told(head, *from)))
            .collect();
        assert_eq!(history.walked(head, &from, 1_000), told);
    }
}

#[test]
fn a_branch_past_the_bound_is_left_uncounted_alone() {
    let mut history = left_behind(20, 1);
    history.commits.push((vec![19], 40));
    history.commits.push((vec![], 41));
    let walked = history.walked(20, &[21, 22, 20], 10);
    assert_eq!(
        walked,
        [None, Some(history.told(20, 22)), Some(history.told(20, 20))]
    );
    assert_eq!(history.walked(20, &[23], 10), [None]);
    assert_eq!(history.walked(20, &[23], 30), [Some(history.told(20, 23))]);
}

#[test]
fn branches_of_many_commits_are_counted_as_far_as_one_walk_takes() {
    let commit = |at: usize| match at {
        0 => (vec![], 0),
        first if first % 10 == 1 => (vec![0], first as i64),
        next => (vec![next - 1], next as i64),
    };
    let history = History::of((0..=80).map(commit).collect());
    let tips: Vec<usize> = (1..=8).map(|branch| branch * 10).collect();
    let walked = history.walked(0, &tips, 25);
    assert_eq!(
        walked,
        [Some(history.told(0, 10)), Some(history.told(0, 20))]
    );
    assert_eq!(history.walked(0, &tips, 100).len(), 8);
    assert_eq!(history.walked(0, &tips, 9), [None]);
}

#[test]
fn a_walk_carries_as_many_branches_as_it_can_tell_apart() {
    let history = left_behind(3, TOGETHER + 1);
    let from: Vec<usize> = (4..4 + TOGETHER + 1).collect();
    assert_eq!(history.walked(3, &from, 1_000).len(), TOGETHER);
    assert!(history.walked(3, &[], 1_000).is_empty());
}
