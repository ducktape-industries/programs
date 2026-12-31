//! A place held with a person of another network, on a device: which of its two groups a post is
//! sealed to and where each is kept, the id the next one takes, and whether the other person's keys
//! are here to seal to, asked of their network where they are not.
use conversations_contract::{
    Across, ArchiveRow, Group, KeysAsked, MlsRow, Op, Principal, Resource, place_at, placed,
};
use error::Error;
use mls_view::{Device, Program};

use crate::{Client, Held, Sealed, kept, leaf_keys};

const THERE: &str = "there/";

/// What the other network of a place has told of taking what a sealed one needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crossing {
    Ready,
    /// It has not told that it does.
    Untold,
    /// The link to it is closed.
    Closed,
}

/// The other person's keys, as this network holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerKeys {
    Held,
    Unasked,
    Asked,
    /// Their network took no such ask, and has not told since that it does.
    Untaken,
    /// Refused, with why.
    Refused(String),
    /// The link to their network is closed.
    Closed,
}

/// The other network of a place, by name, and whether a post can be sealed to its person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Afar {
    pub network: String,
    pub keys: PeerKeys,
}

/// One group of a place as this device keeps it: the one this network orders, or the copy of the
/// one the other orders.
pub(crate) struct Kept {
    pub(crate) resource: Resource,
    pub(crate) generation: u64,
    there: bool,
}

pub(crate) fn there(place: &str) -> String {
    format!("{THERE}{place}")
}

pub(crate) fn kept_as<C: Client>(kept_at: &str) -> Kept {
    let (at, generation) = placed(kept_at);
    let there = at.strip_prefix(THERE);
    Kept {
        resource: C::resource(there.unwrap_or(at)),
        generation,
        there: there.is_some(),
    }
}

impl Kept {
    pub(crate) fn of_program(&self, program: &str) -> Kept {
        Kept {
            resource: Resource::new(program, &self.resource.kind, &self.resource.id),
            ..*self
        }
    }

    pub(crate) fn key(&self) -> String {
        let key = self.resource.key();
        match self.there {
            true => there(&key),
            false => key,
        }
    }

    pub(crate) async fn group<H: Device>(self, host: &H) -> Result<Option<Group>, Error> {
        let (resource, generation) = (self.resource, self.generation);
        match self.there {
            true => {
                let generation = Some(generation);
                host.query(conversations_contract::ask::GroupThere {
                    resource,
                    generation,
                })
                .await
            }
            false => {
                host.query(conversations_contract::ask::GroupAt {
                    resource,
                    generation,
                })
                .await
            }
        }
    }

    pub(crate) async fn welcome<H: Device>(
        self,
        host: &H,
        epoch: u64,
    ) -> Result<Option<Vec<u8>>, Error> {
        let (resource, generation) = (self.resource, self.generation);
        match self.there {
            true => {
                host.query(conversations_contract::ask::WelcomeThere {
                    resource,
                    generation,
                    epoch,
                })
                .await
            }
            false => {
                host.query(conversations_contract::ask::WelcomeAt {
                    resource,
                    generation,
                    epoch,
                })
                .await
            }
        }
    }

    pub(crate) async fn commits<H: Device>(
        self,
        host: &H,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let (resource, generation) = (self.resource, self.generation);
        match self.there {
            true => {
                host.query(conversations_contract::ask::CommitsThere {
                    resource,
                    generation,
                    from,
                    limit,
                })
                .await
            }
            false => {
                host.query(conversations_contract::ask::CommitsAt {
                    resource,
                    generation,
                    from,
                    limit,
                })
                .await
            }
        }
    }

    pub(crate) async fn archived<H: Device>(
        self,
        host: &H,
        account: u64,
        from: u64,
        limit: u32,
    ) -> Result<Vec<ArchiveRow>, Error> {
        let (resource, room) = (self.resource, self.generation);
        match self.there {
            true => {
                host.query(conversations_contract::ask::ArchivedThere {
                    resource,
                    room,
                    account,
                    from,
                    limit,
                })
                .await
            }
            false => {
                host.query(conversations_contract::ask::ArchivedAt {
                    resource,
                    room,
                    account,
                    from,
                    limit,
                })
                .await
            }
        }
    }

    pub(crate) fn archive(
        self,
        epoch: u64,
        (generation, devices_epoch): (u64, u64),
        sealed: Vec<u8>,
    ) -> Op {
        let (resource, room) = (self.resource, self.generation);
        match self.there {
            true => Op::ArchiveThere {
                resource,
                room,
                epoch,
                generation,
                devices_epoch,
                sealed,
            },
            false => Op::ArchiveAt {
                resource,
                room,
                epoch,
                generation,
                devices_epoch,
                sealed,
            },
        }
    }
}

fn is_afar(author: &Principal) -> bool {
    matches!(author, Principal::Account(number) if conversations_contract::is_foreign(*number))
}

pub(crate) fn side_of(place: &str, row: &MlsRow) -> String {
    match is_afar(&row.author) {
        true => there(place),
        false => place.to_owned(),
    }
}

pub(crate) fn written_as<C: Client>(row: &MlsRow) -> Option<&str> {
    match is_afar(&row.author) {
        true => C::id_there(&row.message_id),
        false => Some(&row.message_id),
    }
}

pub(crate) async fn group_there<C: Client>(
    host: &C::Host,
    place: &str,
) -> Result<Option<Group>, Error> {
    if !C::between_networks(place) {
        return Ok(None);
    }
    let asked = conversations_contract::ask::GroupThere {
        resource: C::resource(place),
        generation: None,
    };
    host.query(asked).await
}

async fn across<C: Client>(host: &C::Host, place: &str) -> Result<Option<Across>, Error> {
    if !C::between_networks(place) {
        return Ok(None);
    }
    let resource = C::resource(place);
    let across = host
        .query(conversations_contract::ask::Across { resource })
        .await?;
    Ok(across.and_then(|across| across.read()))
}

pub(crate) async fn refused_there<C: Client>(host: &C::Host, place: &str) -> Result<bool, Error> {
    let across = across::<C>(host, place).await?;
    Ok(across.is_some_and(|across| across.refused))
}

pub(crate) async fn name_next<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    kept_at: &str,
) -> Result<(), Error> {
    match across::<C>(host, place).await? {
        Some(across) => mls_view::name(host, held, kept_at, &across.next_group).await,
        None => Ok(()),
    }
}

pub(crate) async fn credential<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    author: &Principal,
) -> Result<Option<Vec<u8>>, Error> {
    let Principal::Account(number) = author else {
        return Ok(None);
    };
    if !is_afar(author) {
        return Ok(Some(conversations_contract::credential(
            &held.chain,
            *number,
        )));
    }
    if let Some(known) = held.local.afar.borrow().get(place) {
        return Ok(Some(known.clone()));
    }
    let across = across::<C>(host, place).await?;
    let Some(across) = across.filter(|across| across.theirs == *number) else {
        return Ok(None);
    };
    let credential = conversations_contract::credential(across.network.as_bytes(), across.account);
    let mut known = held.local.afar.borrow_mut();
    known.insert(place.to_owned(), credential.clone());
    Ok(Some(credential))
}

async fn holds_keys<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    theirs: u64,
) -> Result<bool, Error> {
    let standing = leaf_keys::<C>(host, vec![theirs]).await?;
    let Some(key) = standing.get(&theirs) else {
        return Ok(false);
    };
    let group = crate::group::<C>(host, place).await?;
    let leaves = group.map(|group| group.leaves).unwrap_or_default();
    let seated = (leaves.iter().flatten())
        .any(|leaf| leaf.account == theirs && leaf.mls_signature_key == *key);
    if seated {
        return Ok(true);
    }
    let device = conversations_contract::account_device(&kept::<C>(host, held).await?, theirs);
    let offered = <Sealed<C> as Program>::key_packages(host, vec![device]).await?;
    Ok(!offered.is_empty())
}

pub async fn peer<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<Option<Afar>, Error> {
    let Some(across) = across::<C>(host, place).await? else {
        return Ok(None);
    };
    let keys = match holds_keys::<C>(host, held, place, across.theirs).await? {
        true => PeerKeys::Held,
        false => match (C::crossing(host, place).await?, across.asked) {
            (Crossing::Closed, _) => PeerKeys::Closed,
            (_, Some(KeysAsked::Open)) => PeerKeys::Asked,
            (_, Some(KeysAsked::Refused(why))) => PeerKeys::Refused(why.sentence),
            (Crossing::Untold, Some(KeysAsked::Untaken)) => PeerKeys::Untaken,
            (Crossing::Ready, Some(KeysAsked::Untaken)) | (_, None) => PeerKeys::Unasked,
        },
    };
    Ok(Some(Afar {
        network: across.network,
        keys,
    }))
}

pub async fn reach<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    pressed: bool,
) -> Result<Option<Afar>, Error> {
    let Some(afar) = peer::<C>(host, held, place).await? else {
        return Ok(None);
    };
    let asks = match &afar.keys {
        PeerKeys::Unasked => true,
        PeerKeys::Refused(_) => pressed,
        PeerKeys::Held | PeerKeys::Asked | PeerKeys::Untaken | PeerKeys::Closed => false,
    };
    if asks {
        let resource = C::resource(place);
        C::submit(host, Op::AskKeys { resource }).await.taken()?;
        return Ok(Some(Afar {
            keys: PeerKeys::Asked,
            ..afar
        }));
    }
    Ok(Some(afar).filter(|afar| afar.keys != PeerKeys::Held))
}

pub(crate) fn label(key: &str, generation: u64, account: u64, epoch: u64) -> String {
    format!("archive {} {account} {epoch}", place_at(key, generation))
}
