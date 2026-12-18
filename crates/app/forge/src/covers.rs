//! Which source head a review covers: the commit it is pinned at, and each commit after it that
//! only merges the change's target in cleanly, with no conflict resolved and no line of its own.

use ::program::{Error, QueryCtx};
use gitcore::walk::{Verdict, is_ancestor, merge_base};
use gitcore::{Commit, Error as GitError, Kind, Objects, Oid};

use crate::objects::ObjectStore;
use crate::ops::{cap, refusal_of};
use crate::state::{load_bounds, load_ref, parse_oid};

pub(crate) fn review_covers(
    ctx: &QueryCtx,
    repo: &str,
    into: &[u8],
    reviewed: &str,
    head: &Oid,
) -> Result<bool, Error> {
    let hash = head.hash();
    let reviewed = parse_oid(hash, reviewed)?;
    if reviewed == *head {
        return Ok(true);
    }
    let Some(target) = load_ref(ctx, repo, into, hash)? else {
        return Ok(false);
    };
    let bounds = load_bounds(ctx)?;
    let walk = TargetMerges {
        objects: ObjectStore::new(ctx),
        target,
        log_walk: cap(bounds.log_walk),
        merge_cost: cap(bounds.merge_cost),
    };
    match walk.lead_back_to(&reviewed, head) {
        Ok(covered) => Ok(covered),
        Err(GitError::CapReached) => Ok(false),
        Err(refused) => Err(refusal_of(refused)),
    }
}

struct TargetMerges<'a> {
    objects: ObjectStore<'a>,
    target: Oid,
    log_walk: usize,
    merge_cost: usize,
}

impl TargetMerges<'_> {
    fn lead_back_to(&self, reviewed: &Oid, head: &Oid) -> gitcore::Result<bool> {
        let mut at = *head;
        for _ in 0..self.log_walk {
            if at == *reviewed {
                return Ok(true);
            }
            let Some(before) = self.merged_the_target_in(&at)? else {
                return Ok(false);
            };
            at = before;
        }
        Err(GitError::CapReached)
    }

    fn merged_the_target_in(&self, id: &Oid) -> gitcore::Result<Option<Oid>> {
        let commit = self.commit(id)?;
        let [before, taken] = commit.parents.as_slice() else {
            return Ok(None);
        };
        match is_ancestor(&self.objects, taken, &self.target, self.log_walk)? {
            Verdict::Yes => {}
            Verdict::No => return Ok(None),
            Verdict::CapReached => return Err(GitError::CapReached),
        }
        let Some(base) = merge_base(&self.objects, before, taken, self.log_walk)? else {
            return Ok(None);
        };
        let merge = gitcore::merge::trees(
            &self.objects,
            Some(&self.commit(&base)?.tree),
            &self.commit(before)?.tree,
            &self.commit(taken)?.tree,
            self.merge_cost,
        )?;
        let merged_cleanly = merge.conflicts.is_empty();
        let adds_nothing_of_its_own = merge.tree == commit.tree;
        let only_merged_the_target = merged_cleanly && adds_nothing_of_its_own;
        Ok(only_merged_the_target.then_some(*before))
    }

    fn commit(&self, id: &Oid) -> gitcore::Result<Commit> {
        let object = self.objects.get(id)?.ok_or(GitError::MissingObject(*id))?;
        if object.kind != Kind::Commit {
            return Err(GitError::WrongKind {
                id: *id,
                expected: Kind::Commit,
            });
        }
        Commit::parse(&object.body, id.hash())
    }
}
