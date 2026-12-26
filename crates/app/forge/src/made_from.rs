//! History as a merge reads it: git's own, a rebased commit's way back to what it was rebased from, and
//! a squash's way back to the commits it was made from, where one of the sides read stands on those.
//! What only squashes name may be collected, so it counts for nothing, collected or not yet.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use gitcore::walk::{ReadOnce, commits};
use gitcore::{Link, Object, Objects, Oid};

use crate::objects::ObjectStore;
use crate::state::MadeFrom;

pub(crate) struct ThroughSquashes<'a> {
    store: ObjectStore<'a>,
    history: ReadOnce<ObjectStore<'a>>,
    made: RefCell<BTreeMap<Oid, Option<Rc<MadeFrom>>>>,
    stood_on: BTreeSet<Oid>,
}

impl<'a> ThroughSquashes<'a> {
    pub(crate) fn between(
        store: ObjectStore<'a>,
        sides: &[Oid],
        walk: usize,
    ) -> gitcore::Result<ThroughSquashes<'a>> {
        let without_squashes = ThroughSquashes {
            history: ReadOnce::of(store.clone()),
            store,
            made: RefCell::default(),
            stood_on: BTreeSet::new(),
        };
        let mut stood_on = BTreeSet::new();
        for side in sides {
            for other in sides {
                stood_on.extend(commits(&without_squashes, &[*side], &[*other], walk)?);
            }
        }
        Ok(ThroughSquashes {
            stood_on,
            ..without_squashes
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
            if let Some(made) = self.made_from(&id)? {
                brought.extend(made.commits.iter().cloned());
            }
        }
        Ok(brought.into_iter().collect())
    }

    fn made_from(&self, id: &Oid) -> gitcore::Result<Option<Rc<MadeFrom>>> {
        let known = self.made.borrow().get(id).cloned();
        if let Some(made) = known {
            return Ok(made);
        }
        let made = self.store.made_from(id)?.map(Rc::new);
        self.made.borrow_mut().insert(*id, made.clone());
        Ok(made)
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
        if let Some(made) = self.made_from(id)? {
            if let Some(rebased) = &made.rebased {
                commit.parents.push(Oid::from_bytes(id.hash(), rebased)?);
            }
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
