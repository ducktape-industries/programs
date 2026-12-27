//! Which source head a review covers: the commit it is pinned at, and each commit after it that
//! only merges the change's target in cleanly, with no conflict resolved and no line of its own.

use ::program::{Error, QueryCtx};
use gitcore::merge::{Base, Reach};
use gitcore::walk::{ReadOnce, Verdict, is_ancestor, merge_bases};
use gitcore::{CommitLink, Error as GitError, Kind, Link, Objects, Oid};

use crate::made_from::ThroughSquashes;
use crate::objects::ObjectStore;
use crate::ops::{reach, refusal_of};
use crate::spine::{Reads, Shortened};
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
    let store = ObjectStore::new(ctx);
    let walk = TargetMerges {
        objects: ReadOnce::of(store.clone()),
        store,
        target,
        reach: reach(&load_bounds(ctx)?),
    };
    match walk.lead_back_to(&reviewed, head) {
        Ok(covered) => Ok(covered),
        Err(GitError::CapReached) => Ok(false),
        Err(refused) => Err(refusal_of(refused)),
    }
}

struct TargetMerges<'a> {
    store: ObjectStore<'a>,
    objects: ReadOnce<ObjectStore<'a>>,
    target: Oid,
    reach: Reach,
}

impl TargetMerges<'_> {
    fn lead_back_to(&self, reviewed: &Oid, head: &Oid) -> gitcore::Result<bool> {
        let mut at = *head;
        for _ in 0..self.reach.walk {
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
        let (store, walk) = (self.store.clone(), self.reach.walk);
        let (taken_alone, target) = ([*taken], [self.target]);
        let ours = Shortened::between(store.clone(), Reads::AsGit, &taken_alone, &target, walk)?;
        match is_ancestor(&ReadOnce::of(ours), taken, &self.target, walk)? {
            Verdict::Yes => {}
            Verdict::No => return Ok(None),
            Verdict::CapReached => return Err(GitError::CapReached),
        }
        let history = &ThroughSquashes::between(store, &[*before], &taken_alone, walk)?;
        let bases = merge_bases(history, &[*before], taken, walk)?;
        let Some(base) = Base::of(history, &bases, self.reach)? else {
            return Ok(None);
        };
        let (ours, theirs) = (self.commit(before)?.tree, self.commit(taken)?.tree);
        let merge = base.merge(&ours, &theirs, self.reach)?;
        let merged_cleanly = merge.conflicts.is_empty();
        let adds_nothing_of_its_own = merge.tree == commit.tree;
        let only_merged_the_target = merged_cleanly && adds_nothing_of_its_own;
        Ok(only_merged_the_target.then_some(*before))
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
