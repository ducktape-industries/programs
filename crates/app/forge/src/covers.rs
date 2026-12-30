//! Which source head an approval covers: the commit it is pinned at, and each after it that only merges the
//! change's target in cleanly, with no line of its own. Whether an approved commit stands beneath the head is
//! read from links alone; only then are the merges above it made again, once for all approvals.
use std::collections::BTreeSet;

use ::program::{Error, QueryCtx};
use gitcore::merge::{Base, Reach};
use gitcore::walk::{ReadOnce, Verdict, is_ancestor, merge_bases};
use gitcore::{CommitLink, Error as GitError, Kind, Link, Objects, Oid};

use crate::made_from::ThroughSquashes;
use crate::objects::ObjectStore;
use crate::ops::{reach, refusal_of};
use crate::spine::{Reads, Shortened};
use crate::state::{load_bounds, load_ref};

pub(crate) fn one_covers(
    ctx: &QueryCtx,
    repo: &str,
    into: &[u8],
    approved: &BTreeSet<Oid>,
    head: &Oid,
) -> Result<bool, Error> {
    if approved.contains(head) {
        return Ok(true);
    }
    let Some(target) = load_ref(ctx, repo, into, head.hash())? else {
        return Ok(false);
    };
    let store = ObjectStore::new(ctx);
    let way = WayDown {
        objects: ReadOnce::of(store.clone()),
        store,
        target,
        reach: reach(&load_bounds(ctx)?),
    };
    match way.only_merges_the_target_in(approved, head) {
        Ok(covered) => Ok(covered),
        Err(GitError::CapReached) => Ok(false),
        Err(refused) => Err(refusal_of(refused)),
    }
}

/// A commit that takes another history into the one before it.
struct Merged {
    before: Oid,
    taken: Oid,
    tree: Oid,
}

/// The way from a head down its first parents.
struct WayDown<'a> {
    store: ObjectStore<'a>,
    objects: ReadOnce<ObjectStore<'a>>,
    target: Oid,
    reach: Reach,
}

impl WayDown<'_> {
    fn only_merges_the_target_in(
        &self,
        approved: &BTreeSet<Oid>,
        head: &Oid,
    ) -> gitcore::Result<bool> {
        let Some(merges) = self.merges_down_to_an_approved_commit(approved, head)? else {
            return Ok(false);
        };
        for merged in &merges {
            if !self.took_the_target(merged)? {
                return Ok(false);
            }
        }
        for merged in &merges {
            if !self.adds_nothing_of_its_own(merged)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn merges_down_to_an_approved_commit(
        &self,
        approved: &BTreeSet<Oid>,
        head: &Oid,
    ) -> gitcore::Result<Option<Vec<Merged>>> {
        let mut merges = Vec::new();
        let mut at = *head;
        while !approved.contains(&at) {
            if merges.len() >= self.reach.walk {
                return Err(GitError::CapReached);
            }
            let commit = self.commit(&at)?;
            let [before, taken] = commit.parents[..] else {
                return Ok(None);
            };
            merges.push(Merged {
                before,
                taken,
                tree: commit.tree,
            });
            at = before;
        }
        Ok(Some(merges))
    }

    fn took_the_target(&self, merged: &Merged) -> gitcore::Result<bool> {
        let (store, walk) = (self.store.clone(), self.reach.walk);
        let (taken, target) = ([merged.taken], [self.target]);
        let history = Shortened::between(store, Reads::AsGit, &taken, &target, walk)?;
        match is_ancestor(&ReadOnce::of(history), &merged.taken, &self.target, walk)? {
            Verdict::Yes => Ok(true),
            Verdict::No => Ok(false),
            Verdict::CapReached => Err(GitError::CapReached),
        }
    }

    fn adds_nothing_of_its_own(&self, merged: &Merged) -> gitcore::Result<bool> {
        let (store, walk) = (self.store.clone(), self.reach.walk);
        let (before, taken) = ([merged.before], [merged.taken]);
        let history = &ThroughSquashes::between(store, &before, &taken, walk)?;
        let bases = merge_bases(history, &before, &merged.taken, walk)?;
        let Some(base) = Base::of(history, &bases, self.reach)? else {
            return Ok(false);
        };
        let ours = self.commit(&merged.before)?.tree;
        let theirs = self.commit(&merged.taken)?.tree;
        let again = base.merge(&ours, &theirs, self.reach)?;
        let merged_cleanly = again.conflicts.is_empty();
        Ok(merged_cleanly && again.tree == merged.tree)
    }

    fn commit(&self, id: &Oid) -> gitcore::Result<CommitLink> {
        match self.objects.link(id)?.ok_or(GitError::MissingObject(*id))? {
            Link::Commit(commit) => Ok(commit),
            _ => Err(GitError::WrongKind {
                id: *id,
                expected: Kind::Commit,
            }),
        }
    }
}
