//! History as a merge reads it: git's own, a rebased commit's way back to what it was rebased from, and
//! a squash's way back to the commits it was made from, where one of the sides read stands on those.
//! What only squashes name may be collected, so it counts for nothing, collected or not yet.

use std::collections::BTreeSet;

use gitcore::walk::{ReadOnce, commits};
use gitcore::{Link, Object, Objects, Oid};

use crate::objects::ObjectStore;
use crate::spine::{Reads, Shortened};

pub(crate) struct ThroughSquashes<'a> {
    store: ObjectStore<'a>,
    history: ReadOnce<Shortened<'a>>,
    stood_on: BTreeSet<Oid>,
}

impl<'a> ThroughSquashes<'a> {
    pub(crate) fn between(
        store: ObjectStore<'a>,
        sides: &[Oid],
        long: &[Oid],
        walk: usize,
    ) -> gitcore::Result<ThroughSquashes<'a>> {
        let read = Shortened::between(store.clone(), Reads::ForAMerge, sides, long, walk)?;
        let history = ReadOnce::of(read);
        let every_side = [sides, long].concat();
        let mut stood_on = BTreeSet::new();
        for side in &every_side {
            for other in &every_side {
                stood_on.extend(commits(&history, &[*side], &[*other], walk)?);
            }
        }
        Ok(ThroughSquashes {
            store,
            history,
            stood_on,
        })
    }

    pub(crate) fn brought(
        &self,
        source: Oid,
        onto: Oid,
        walk: usize,
    ) -> gitcore::Result<Vec<Vec<u8>>> {
        let mut brought = BTreeSet::new();
        for id in commits(self, &[source], &[onto], walk)? {
            brought.insert(id.as_bytes().to_vec());
            if let Some(made) = self.store.made_from(&id)? {
                brought.extend(made.commits.iter().cloned());
            }
        }
        Ok(brought.into_iter().collect())
    }
}

impl Objects for ThroughSquashes<'_> {
    fn get(&self, id: &Oid) -> gitcore::Result<Option<Object>> {
        self.history.get(id)
    }

    fn has(&self, id: &Oid) -> gitcore::Result<bool> {
        self.history.has(id)
    }

    fn link(&self, id: &Oid) -> gitcore::Result<Option<Link>> {
        let mut commit = match self.history.link(id)? {
            Some(Link::Commit(commit)) => commit,
            another => return Ok(another),
        };
        if let Some(made) = self.store.made_from(id)? {
            for squashed in &made.commits {
                let squashed = Oid::from_bytes(id.hash(), squashed)?;
                if self.stood_on.contains(&squashed) {
                    commit.parents.push(squashed);
                }
            }
        }
        Ok(Some(Link::Commit(commit)))
    }
}
