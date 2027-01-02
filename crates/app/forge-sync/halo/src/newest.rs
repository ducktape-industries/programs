//! What goes of a branch asked as it stands: what it got since the commit the asker holds, or the newest
//! commit alone. An asker says itself what it holds, and a forge keeps the objects of every repository
//! together, so that counts only where this network gave it: an older commit, or one of another
//! repository, would else bring the history the asker may not have.
use std::collections::{BTreeMap, BTreeSet};

use forge_contract::CommitInfo;
use gitcore::walk::{Closed, Listed, Pending, Walk};
use gitcore::{Hash, Kind, Oid};
use program::Error;

use crate::objects::git;

pub(crate) struct Newest {
    commits: Vec<CommitInfo>,
    /// The tree of each commit that goes or that the asker has, by the commit's id.
    trees: BTreeMap<String, String>,
    /// The commit it goes on from, or the newest itself where that goes alone.
    from: String,
}

impl Newest {
    pub(crate) fn alone(tip: CommitInfo) -> Newest {
        Newest {
            trees: BTreeMap::from([(tip.oid.clone(), tip.tree.clone())]),
            from: tip.oid.clone(),
            commits: vec![tip],
        }
    }

    /// Out of what the branch got since the commit `given`, which the asker has. None where the branch
    /// stands on that one no more, as after it was moved back, or where `held` is neither it nor later.
    pub(crate) fn after(held: &str, given: &CommitInfo, since: Vec<CommitInfo>) -> Option<Newest> {
        let stands_on_it = since
            .iter()
            .any(|commit| commit.parents.contains(&given.oid));
        let known: BTreeMap<&str, &CommitInfo> = since
            .iter()
            .chain([given])
            .map(|commit| (commit.oid.as_str(), commit))
            .collect();
        known.get(held).filter(|_| stands_on_it)?;
        let had = reached(held, &known);
        let trees = known
            .values()
            .map(|commit| (commit.oid.clone(), commit.tree.clone()))
            .collect();
        let commits: Vec<CommitInfo> = since
            .into_iter()
            .filter(|commit| !had.contains(&commit.oid))
            .collect();
        (!commits.is_empty()).then(|| Newest {
            commits,
            trees,
            from: held.to_owned(),
        })
    }

    pub(crate) fn from(&self) -> String {
        self.from.clone()
    }

    /// The commits that go without a parent of theirs, which comes from before what the asker has.
    pub(crate) fn cut(&self) -> Vec<String> {
        let is_cut = |commit: &&CommitInfo| {
            let mut parents = commit.parents.iter();
            parents.any(|parent| !self.trees.contains_key(parent))
        };
        let cut = self.commits.iter().filter(is_cut);
        cut.map(|commit| commit.oid.clone()).collect()
    }

    /// The commits, listed, with the tree of each still to be read for what neither a parent's nor the
    /// held one's names.
    pub(crate) fn begun(&self, hash: Hash) -> Result<Closed, Error> {
        let id = |hex: &String| Oid::from_hex(hash, hex).map_err(git);
        let mut begun = Closed {
            listed: Vec::new(),
            next: Walk::default(),
        };
        for commit in &self.commits {
            let had = commit.parents.iter().chain([&self.from]);
            let had = had.filter(|had| **had != commit.oid);
            let against: BTreeSet<&String> = had.filter_map(|had| self.trees.get(had)).collect();
            begun.listed.push(Listed {
                id: id(&commit.oid)?,
                kind: Kind::Commit,
            });
            begun.next.trees.push(Pending {
                tree: id(&commit.tree)?,
                against: against.into_iter().map(id).collect::<Result<_, _>>()?,
                from: 0,
            });
        }
        Ok(begun)
    }
}

/// `from` and every commit under it, of those known.
fn reached(from: &str, known: &BTreeMap<&str, &CommitInfo>) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    let mut next = vec![from];
    while let Some(oid) = next.pop() {
        let Some(commit) = known.get(oid) else {
            continue;
        };
        if reached.insert(commit.oid.clone()) {
            next.extend(commit.parents.iter().map(String::as_str));
        }
    }
    reached
}
