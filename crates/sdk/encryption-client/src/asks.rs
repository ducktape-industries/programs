//! What the code of a program is answered on this device, about things of that program alone.
use std::collections::BTreeSet;

use borsh::to_vec;
use encryption_contract::{Op, SCHEME, ask};
use encryption_role::{
    Ask, Brought, DAMAGED, KEY_BEHIND, Key, NO_KEY, NOT_ALLOWED, Resource, Sealed, Until,
};
use error::Error;
use thing_keys::{NONCE, RANDOM, ThingKey, seal_to};

use crate::opening::{Opened, Unopened};
use crate::{Bound, Client, Opener, refused};

/// Whether a version of a thing's key does here what it is waited for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Usable {
    /// This one does.
    Now(u32),
    /// Once this device has one of these versions of its account's own key.
    With(BTreeSet<u32>),
    /// Once a device of somebody who opens the thing made or copied its key.
    Later,
    /// As `Later`, where what was handed to this account does not open.
    Broken,
}

fn why(code: &str, thing: &Resource, what: &str) -> Error {
    Error::new(code, format!("{} {}: {what}", thing.kind, thing.id))
}

fn no_key(thing: &Resource) -> Error {
    why(NO_KEY, thing, "this device has no key of it yet")
}

fn behind(thing: &Resource) -> Error {
    why(KEY_BEHIND, thing, "its next key is not made yet")
}

fn written<T: borsh::BorshSerialize>(answer: &T) -> Vec<u8> {
    to_vec(answer).expect("writing to memory does not fail")
}

impl<C: Client> Opener<C> {
    pub async fn answer(&self, asker: &str, asked: Ask) -> Result<Vec<u8>, Error> {
        let own = |kind: &str, id: &str| Resource::new(asker, kind, id);
        match asked {
            Ask::Encrypt {
                kind,
                id,
                item,
                plain,
            } => {
                let sealed = self.encrypt(&own(&kind, &id), &item, &plain).await?;
                Ok(written(&sealed))
            }
            Ask::Decrypt {
                kind,
                id,
                item,
                sealed,
            } => self.decrypt(&own(&kind, &id), &item, &sealed).await,
            Ask::Bring {
                kind,
                id,
                name,
                key,
            } => {
                self.bring(own(&kind, &id), name, &key).await?;
                Ok(Vec::new())
            }
            Ask::Brought { kind, id, name } => {
                let keys = self.brought(&own(&kind, &id), &name).await?;
                Ok(written(&keys))
            }
            Ask::Comes { kind, id, version } => {
                let thing = own(&kind, &id);
                match self.opens(&thing, version).await? {
                    Usable::Now(_) => Ok(written(&true)),
                    Usable::Broken => Ok(written(&false)),
                    Usable::With(_) | Usable::Later => Err(no_key(&thing)),
                }
            }
            Ask::Wait { kind, id, until } => {
                let thing = own(&kind, &id);
                match (self.came(&thing, until).await?, until) {
                    (Usable::Now(version), _) => Ok(written(&version)),
                    (_, Until::Next { .. }) => Err(behind(&thing)),
                    (_, Until::Opens { .. }) => Err(no_key(&thing)),
                }
            }
        }
    }

    async fn stands(&self, thing: &Resource) -> Result<(Bound, Key), Error> {
        let thing = thing.clone();
        let asked = ask::Key {
            thing: thing.clone(),
        };
        let key = self.client.query(asked).await?;
        let key = key.filter(|key| key.version > 0);
        let key = key.ok_or_else(|| no_key(&thing))?;
        let bound_to = key.bound_to.to_string();
        let of = Bound { thing, bound_to };
        self.things.borrow_mut().insert(of.thing.key(), of.clone());
        Ok((of, key))
    }

    fn decrypted(&self, thing: &Resource, item: &str, sealed: &Sealed) -> Option<Vec<u8>> {
        let of = self.things.borrow().get(&thing.key()).cloned()?;
        let key = self.had(&of, sealed.version)?;
        let at = of.at(&self.network, sealed.version);
        key.decrypt(&at, item, &sealed.bytes).ok()
    }

    async fn reached(&self, of: &Bound, version: u32) -> Result<Opened, Error> {
        self.reach(of, version).await.map_err(|refused| {
            match refused.code == error::code::UNAUTHORIZED {
                true => Error::new(NOT_ALLOWED, refused.message),
                false => refused,
            }
        })
    }

    async fn opened(&self, of: &Bound, version: u32) -> Result<ThingKey, Error> {
        let opened = self.reached(of, version).await?;
        opened.map_err(|_| no_key(&of.thing))
    }

    async fn encrypt(&self, thing: &Resource, item: &str, plain: &[u8]) -> Result<Sealed, Error> {
        let (of, key) = self.stands(thing).await?;
        if !key.is_current {
            return Err(behind(thing));
        }
        let version = key.version;
        let at = of.at(&self.network, version);
        let bytes = match self.opened(&of, version).await {
            Ok(opened) => opened.encrypt(&at, item, plain, self.drawn::<NONCE>().await?),
            Err(refusal) if [NOT_ALLOWED, NO_KEY].contains(&refusal.code.as_str()) => {
                let public = key.public.filter(|public| public.scheme == SCHEME);
                let public = public.ok_or_else(|| {
                    Error::new(
                        error::code::UNSUPPORTED,
                        "this app does not know how the thing's key is sealed to: update it",
                    )
                })?;
                seal_to(&public.key, &at, item, plain, self.drawn::<RANDOM>().await?)
            }
            Err(refusal) => return Err(refusal),
        };
        let bytes = bytes.map_err(refused)?;
        Ok(Sealed { version, bytes })
    }

    async fn decrypt(
        &self,
        thing: &Resource,
        item: &str,
        sealed: &Sealed,
    ) -> Result<Vec<u8>, Error> {
        if let Some(plain) = self.decrypted(thing, item, sealed) {
            return Ok(plain);
        }
        let (of, key) = self.stands(thing).await?;
        let damaged = || {
            why(
                DAMAGED,
                thing,
                "this text is not under its key and its name",
            )
        };
        let is_a_version = (1..=key.version).contains(&sealed.version);
        if !is_a_version {
            return Err(damaged());
        }
        let key = self.opened(&of, sealed.version).await?;
        let at = of.at(&self.network, sealed.version);
        key.decrypt(&at, item, &sealed.bytes).map_err(|_| damaged())
    }

    async fn bring(&self, thing: Resource, name: String, key: &[u8; 32]) -> Result<(), Error> {
        let (of, stands) = self.stands(&thing).await?;
        let newest = self.opened(&of, stands.version).await?;
        let at = of.at(&self.network, stands.version);
        let bytes = newest.bring(&at, &name, key, self.drawn::<NONCE>().await?);
        let sealed = Sealed {
            version: stands.version,
            bytes: bytes.map_err(refused)?,
        };
        let bring = Op::Bring {
            thing,
            name,
            sealed,
        };
        self.client.send(bring).await
    }

    async fn brought(&self, thing: &Resource, name: &str) -> Result<Vec<[u8; 32]>, Error> {
        let (of, _) = self.stands(thing).await?;
        let read = self.every(|page| ask::Brought {
            thing: thing.clone(),
            page,
        });
        let mut keys = Vec::new();
        for Brought { sealed, .. } in read.await?.into_iter().filter(|row| row.name == name) {
            let Ok(under) = self.opened(&of, sealed.version).await else {
                continue;
            };
            let at = of.at(&self.network, sealed.version);
            let opened = under.brought(&at, name, &sealed.bytes);
            keys.extend(opened.ok().filter(|key| !keys.contains(key)));
        }
        Ok(keys)
    }

    async fn next(&self, thing: &Resource, after: Option<u32>) -> Result<Usable, Error> {
        let asked = ask::Key {
            thing: thing.clone(),
        };
        let key = self.client.query(asked).await?;
        let key = key.filter(|key| key.is_current & (Some(key.version) > after));
        Ok(key.map_or(Usable::Later, |key| Usable::Now(key.version)))
    }

    async fn opens(&self, thing: &Resource, version: u32) -> Result<Usable, Error> {
        let of = match self.stands(thing).await {
            Ok((of, key)) if key.version >= version => of,
            Ok(_) => return Ok(Usable::Later),
            Err(refused) if refused.code == NO_KEY => return Ok(Usable::Later),
            Err(refused) => return Err(refused),
        };
        Ok(match self.reached(&of, version).await? {
            Ok(_) => Usable::Now(version),
            Err(Unopened::Lacks(versions)) => Usable::With(versions),
            Err(Unopened::NoCopy) => Usable::Later,
            Err(Unopened::Broken) => Usable::Broken,
        })
    }

    pub(crate) async fn came(&self, thing: &Resource, until: Until) -> Result<Usable, Error> {
        match until {
            Until::Next { after } => self.next(thing, after).await,
            Until::Opens { version } => self.opens(thing, version).await,
        }
    }

    pub async fn usable(&self, thing: &Resource) -> Result<Usable, Error> {
        let Usable::Now(newest) = self.next(thing, None).await? else {
            return Ok(Usable::Later);
        };
        match self.opens(thing, newest).await {
            Err(refused) if refused.code == NOT_ALLOWED => Ok(Usable::Now(newest)),
            stands => stands,
        }
    }
}
