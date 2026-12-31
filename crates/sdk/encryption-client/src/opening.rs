//! The keys of a thing's versions that this device opens: the newest by its account's own copy, those
//! before it by the one that comes after. Each is opened once and held in memory.
use std::collections::BTreeSet;

use encryption_contract::{CopyState, Held, KeyCopy, Op, Version, ask};
use error::Error;
use mls_role::Answer;
use thing_keys::{Lent, Link, ThingKey, back_from};

use crate::{Bound, Client, Opener, PageRequest};

const VERSIONS_AT_ONCE: u64 = 20;

/// Why a version's key is not had here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unopened {
    /// This account has no copy that leads to it.
    NoCopy,
    /// A copy that leads to it is under each of these versions of the account's own key, which this device
    /// has not got yet.
    Lacks(BTreeSet<u32>),
    /// The copy, or the key in it, is not of the version it is said to be.
    Broken,
}

pub(crate) type Opened = Result<ThingKey, Unopened>;

/// The newest key of each thing an account opens, as far as this device opens them.
#[derive(Debug, Default)]
pub struct Newest {
    pub lent: Vec<Lent>,
    pub lacks: BTreeSet<u32>,
    pub unsaid: Vec<Error>,
}

impl<C: Client> Opener<C> {
    pub(crate) fn had(&self, of: &Bound, version: u32) -> Option<ThingKey> {
        self.keys.borrow().get(&of.of(version)).cloned()
    }

    pub(crate) fn holds(&self, of: &Bound, version: u32, key: &ThingKey) {
        self.keys.borrow_mut().insert(of.of(version), key.clone());
    }

    async fn by_copy(
        &self,
        of: &Bound,
        version: u32,
        public: &[u8],
        copy: &KeyCopy,
    ) -> Result<Opened, Error> {
        let label = of.at(&self.network, version).copy_label();
        let answered = self
            .client
            .open(copy.under, label, copy.sealed.clone())
            .await?;
        let plain = match answered {
            Answer::Plain(plain) => plain,
            Answer::Waiting | Answer::Ready | Answer::Gone => {
                return Ok(Err(Unopened::Lacks(BTreeSet::from([copy.under]))));
            }
            Answer::Broken => return Ok(Err(Unopened::Broken)),
        };
        let key = <[u8; thing_keys::KEY]>::try_from(plain).map(ThingKey::new);
        let key = key.ok().filter(|key| key.public() == public);
        if let Some(key) = &key {
            self.holds(of, version, key);
        }
        Ok(key.ok_or(Unopened::Broken))
    }

    pub(crate) async fn reach(&self, of: &Bound, version: u32) -> Result<Opened, Error> {
        let _alone = self.reaching.lock().await;
        if let Some(key) = self.had(of, version) {
            return Ok(Ok(key));
        }
        let versions = self.versions(of, version).await?;
        self.reach_among(of, version, &versions).await
    }

    pub(crate) async fn versions(&self, of: &Bound, back_to: u32) -> Result<Vec<Version>, Error> {
        let mut versions: Vec<Version> = Vec::new();
        let mut page = PageRequest::first(VERSIONS_AT_ONCE);
        loop {
            let thing = of.thing.clone();
            let read = self.client.query(ask::Versions { thing, page }).await?;
            versions.extend(read.items);
            let is_there = versions.last().is_none_or(|last| last.version <= back_to);
            match read.next.filter(|_| !is_there) {
                Some(next) => page = PageRequest::resume(Some(next), VERSIONS_AT_ONCE),
                None => return Ok(versions),
            }
        }
    }

    pub(crate) async fn reach_among(
        &self,
        of: &Bound,
        version: u32,
        versions: &[Version],
    ) -> Result<Opened, Error> {
        let above = versions.iter().filter(|link| link.version >= version);
        let links: Vec<Link> = above.clone().map(link).collect();
        let mut lacks = BTreeSet::new();
        let mut why = Unopened::NoCopy;
        for (at, above) in above.enumerate() {
            let had = match (self.had(of, above.version), &above.copy) {
                (Some(key), _) => Ok(key),
                (None, Some(copy)) if !lacks.contains(&copy.under) => {
                    self.by_copy(of, above.version, &above.public.key, copy)
                        .await?
                }
                (None, _) => continue,
            };
            let key = match had {
                Ok(key) => key,
                Err(Unopened::Lacks(under)) => {
                    lacks.extend(under);
                    continue;
                }
                Err(unopened) => {
                    why = unopened;
                    continue;
                }
            };
            let named = of.at(&self.network, above.version);
            let before = back_from(&named, (&links[at], &key), &links[at + 1..]);
            for (link, key) in links[at + 1..].iter().zip(&before) {
                self.holds(of, link.version, key);
            }
            if let Some(key) = self.had(of, version) {
                return Ok(Ok(key));
            }
        }
        Ok(Err(match lacks.is_empty() {
            true => why,
            false => Unopened::Lacks(lacks),
        }))
    }

    pub async fn newest(&self) -> Result<Newest, Error> {
        let mut newest = Newest::default();
        for held in self.every(|page| ask::Things { page }).await? {
            let of = Bound {
                thing: held.thing.clone(),
                bound_to: held.bound_to.to_string(),
            };
            let opened = match (self.had(&of, held.version), &held.copy) {
                (Some(key), _) => Ok(key),
                (None, None) => continue,
                (None, Some(copy)) if newest.lacks.contains(&copy.under) => continue,
                (None, Some(copy)) => {
                    self.by_copy(&of, held.version, &held.public.key, copy)
                        .await?
                }
            };
            match opened {
                Ok(key) => newest.lent.push(Lent {
                    bound_to: of.bound_to,
                    kind: of.thing.kind,
                    id: of.thing.id,
                    version: held.version,
                    key: *key.secret(),
                }),
                Err(Unopened::Lacks(under)) => newest.lacks.extend(under),
                Err(Unopened::Broken) => {
                    newest.unsaid.extend(self.says_it_failed(held).await.err());
                }
                Err(Unopened::NoCopy) => {}
            }
        }
        Ok(newest)
    }

    async fn says_it_failed(&self, held: Held) -> Result<(), Error> {
        if held.state != CopyState::Opens {
            return Ok(());
        }
        let failed = Op::CopyFailed {
            thing: held.thing,
            version: held.version,
        };
        self.client.send(failed).await
    }
}

fn link(version: &Version) -> Link<'_> {
    Link {
        version: version.version,
        public: &version.public.key,
        backs: &version.backs,
    }
}
