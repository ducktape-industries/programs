//! chat's sealed rooms on any device: which rooms seal and who reads them (`Rooms`), what one stands
//! at (`read_room`), its posts opened (`shown`), and the order a post is sent in (`send`). What holds
//! the device's member and sends its ops is the client's own (`Holder`).
use std::marker::PhantomData;

use chat_contract::PageRequest;
use conversations_contract::{Op, Resource};
use conversations_sealed::{Client, Crossing, Readers, Sealed, Words};
use error::Error;
use mls_keys::Keys;
use mls_view::Device;

mod opening;
mod reading;
mod sending;

#[cfg(test)]
mod tests;

pub use opening::{Shown, kept, shown};
pub use reading::{
    Direct, Offered, Read, RoomSeal, Shared, commit, enter, is_sealed, read_room, restart,
    seal_room, seals_as_a_group, send_archives, settled,
};
pub use sending::{Awaits, Route, Sent, Through, Unsent, seal_for, send};

/// Where a client keeps its device's member of chat's rooms, and how its ops go out.
pub trait Holder: 'static {
    type Host: Device;
    type Kept;
    type Keys<'a>: Keys
    where
        Self: 'a;

    fn words() -> Words;
    fn open(
        host: &Self::Host,
        chain: Vec<u8>,
        account: u64,
    ) -> impl Future<Output = Result<Self::Kept, Error>>;
    fn keys<'a>(host: &'a Self::Host, kept: &'a Self::Kept) -> Self::Keys<'a>;
    fn submit(host: &Self::Host, op: Op) -> impl Future<Output = conversations_sealed::Sent>;
    fn landed<T>(
        host: &Self::Host,
        op: Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> impl Future<Output = Result<Option<T>, Error>>;
}

/// chat's rooms as conversations-sealed's client reads them.
pub struct Rooms<S>(PhantomData<S>);

pub type Slot<S> = mls_view::Slot<Sealed<Rooms<S>>>;

impl<S: Holder> Client for Rooms<S> {
    const PROGRAM: &'static str = chat_contract::PROGRAM;
    type Host = S::Host;
    type Kept = S::Kept;
    type Keys<'a> = S::Keys<'a>;

    fn words() -> Words {
        S::words()
    }

    async fn open(host: &S::Host, chain: Vec<u8>, account: u64) -> Result<S::Kept, Error> {
        S::open(host, chain, account).await
    }

    fn keys<'a>(host: &'a S::Host, kept: &'a S::Kept) -> S::Keys<'a> {
        S::keys(host, kept)
    }

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat_contract::group_id(chain, place)
    }

    fn resource(place: &str) -> Resource {
        chat_contract::address_of_place(place).resource
    }

    fn place(resource: &Resource) -> String {
        chat_contract::place(&chat_contract::address_of_root_key(&resource.key()))
    }

    async fn readers(host: &S::Host, channel: &str) -> Result<Readers, Error> {
        if let Some((a, b)) = chat_contract::dm_peers(channel) {
            return Ok(Readers {
                accounts: Some(vec![a, b]),
                direct: true,
                archived: false,
            });
        }
        if Self::between_networks(channel) {
            let resource = Self::resource(channel);
            let across = host
                .query(conversations_contract::ask::Across { resource })
                .await?;
            let across = across.and_then(|across| across.read());
            return Ok(Readers {
                accounts: across.map(|across| vec![across.ours, across.theirs]),
                direct: true,
                archived: false,
            });
        }
        let asked = chat_contract::ask::Channel {
            channel_id: channel.to_owned(),
        };
        let Some(info) = host.query(asked).await? else {
            return Ok(Readers::default());
        };
        let archived = info.channel.archived;
        if !info.channel.members_only() {
            return Ok(Readers {
                accounts: None,
                direct: false,
                archived,
            });
        }
        Ok(Readers {
            accounts: Some(seated(host, channel).await?),
            direct: false,
            archived,
        })
    }

    fn between_networks(channel: &str) -> bool {
        chat_contract::foreign_dm_peers(channel).is_some()
    }

    fn id_there(message_id: &str) -> Option<&str> {
        chat_contract::copied_from(message_id).map(|(_, there)| there)
    }

    async fn crossing(host: &S::Host, channel: &str) -> Result<Crossing, Error> {
        let asked = chat_contract::ask::SealsAcross {
            channel_id: channel.to_owned(),
        };
        let told = host.query(asked).await?;
        Ok(match told.and_then(|told| told.read()) {
            Some(chat_contract::SealsAcross::Ready) => Crossing::Ready,
            Some(chat_contract::SealsAcross::Untold) | None => Crossing::Untold,
            Some(chat_contract::SealsAcross::Closed) => Crossing::Closed,
        })
    }

    async fn submit(host: &S::Host, op: Op) -> conversations_sealed::Sent {
        S::submit(host, op).await
    }

    async fn landed<T>(
        host: &S::Host,
        op: Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        S::landed(host, op, shown).await
    }
}

/// The accounts seated in a room.
async fn seated<H: Device>(host: &H, channel: &str) -> Result<Vec<u64>, Error> {
    let mut accounts = Vec::new();
    let mut after = None;
    loop {
        let asked = chat_contract::ask::Members {
            channel_id: channel.to_owned(),
            page: PageRequest::resume(after, u64::MAX),
        };
        let page = host.query(asked).await?;
        accounts.extend(page.items.iter().filter_map(|row| row.principal.account()));
        let Some(next) = page.next else {
            return Ok(accounts);
        };
        after = Some(next);
    }
}

/// Whether a direct room takes sealed posts alone, as chat rules.
async fn sealed_only<H: Device>(host: &H, channel: &str) -> Result<bool, Error> {
    let room = chat_contract::address_of_place(channel).resource;
    let asked = chat_contract::ask::SealedOnly {
        kind: room.kind,
        id: room.id,
    };
    host.query(asked).await
}
