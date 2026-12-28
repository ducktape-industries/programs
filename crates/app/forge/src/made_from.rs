//! History as a merge reads it: git's own, a rebased commit's way back to what it was rebased from until
//! it lands, and a squash's way back to the commits it was made from, where one of the sides read stands
//! on those. What only squashes name may be let go of, so it counts for nothing, gone or not yet. A squash
//! is made from the commits of the changes it lands, never from those of another change that is still open.

use std::collections::BTreeSet;

use ::program::{Error, QueryCtx};
use gitcore::walk::{ReadOnce, commits};
use gitcore::{Link, Object, Objects, Oid};

use crate::ChangeState;
use crate::announced::changes_headed_by;
use crate::objects::ObjectStore;
use crate::ops::refusal_of;
use crate::spine::{Reads, Shortened};
use crate::state::load_change;

/// The changes that land with a source: the one named, and each that stood at its head.
pub(crate) struct Landing<'a> {
    ctx: &'a QueryCtx,
    repo: &'a str,
    changes: BTreeSet<u64>,
}

/// Whose head a commit was.
enum Headed {
    OneThatLands,
    AnotherOpenOne,
    NoneOfThese,
}

impl<'a> Landing<'a> {
    pub(crate) fn of(
        ctx: &'a QueryCtx,
        repo: &'a str,
        source: &Oid,
        change: Option<u64>,
    ) -> Result<Landing<'a>, Error> {
        let at_its_head = changes_headed_by(ctx, repo, &source.to_hex())?;
        Ok(Landing {
            ctx,
            repo,
            changes: at_its_head.into_iter().chain(change).collect(),
        })
    }

    fn headed(&self, commit: &Oid) -> Result<Headed, Error> {
        let mut headed = Headed::NoneOfThese;
        for n in changes_headed_by(self.ctx, self.repo, &commit.to_hex())? {
            if self.changes.contains(&n) {
                headed = Headed::OneThatLands;
                continue;
            }
            if load_change(self.ctx, self.repo, n)?.state == ChangeState::Open {
                return Ok(Headed::AnotherOpenOne);
            }
        }
        Ok(headed)
    }
}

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
        landing: &Landing,
        source: Oid,
        onto: Oid,
        walk: usize,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let mut brought = BTreeSet::new();
        let mut left_to_others = BTreeSet::new();
        let mut under_what_lands = BTreeSet::from([source]);
        let each_before_its_parents = commits(self, &[source], &[onto], walk);
        for id in each_before_its_parents.map_err(refusal_of)? {
            let lands = match landing.headed(&id)? {
                Headed::OneThatLands => true,
                Headed::AnotherOpenOne => false,
                Headed::NoneOfThese => under_what_lands.contains(&id),
            };
            if !lands {
                left_to_others.insert(id.as_bytes().to_vec());
                continue;
            }
            brought.insert(id.as_bytes().to_vec());
            if let Some(Link::Commit(commit)) = self.link(&id).map_err(refusal_of)? {
                under_what_lands.extend(commit.parents);
            }
            if let Some(made) = self.store.made_from(&id).map_err(refusal_of)? {
                brought.extend(made.commits.iter().cloned());
            }
        }
        brought.retain(|id| !left_to_others.contains(id));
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
