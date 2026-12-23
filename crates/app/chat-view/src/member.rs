//! This device's MLS member of chat's sealed rooms, which the view and the notifier share: chat's
//! `conversations_sealed::Client`, who reads a room, and how its ops are sent and seen to land.
use chat_contract::Principal;
use conversations_contract::Op;
use conversations_sealed::{Readers, Sent, Words};
use mls_view::mls_keys;
use view::prelude::*;

use crate::words;

pub(crate) struct Rooms;

impl conversations_sealed::Client for Rooms {
    const PROGRAM: &'static str = chat_contract::PROGRAM;
    const WORDS: Words = Words {
        unopened: words::SEALED_UNOPENED,
        waits_for_a_send: words::SEAL_WAITS_FOR_A_SEND,
        waits_for_a_member: words::SEAL_WAITS_FOR_A_MEMBER,
        not_live: words::DEVICE_NOT_LIVE,
        not_landed: words::SEAL_NOT_LANDED,
    };
    type Host = Host;
    type Kept = mls_keys::Hosted;
    type Keys<'a> = mls_keys::Asked<mls_keys::Hosted>;

    async fn open(host: &Host, _chain: Vec<u8>, _account: u64) -> Result<mls_keys::Hosted, Error> {
        mls_keys::Hosted::open(host, chat_contract::PROGRAM).await
    }

    fn keys<'a>(_host: &'a Host, kept: &'a mls_keys::Hosted) -> mls_keys::Asked<mls_keys::Hosted> {
        mls_keys::Asked(kept.clone())
    }

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat_contract::group_id(chain, place)
    }

    fn resource(place: &str) -> conversations_contract::Resource {
        crate::place::resource(place)
    }

    fn place(resource: &conversations_contract::Resource) -> String {
        crate::place::of_root_key(&resource.key())
    }

    async fn readers(host: &Host, channel: &str) -> Result<Readers, Error> {
        if let Some((a, b)) = chat_contract::dm_peers(channel) {
            return Ok(Readers {
                accounts: Some(vec![a, b]),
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
        let unsealed = Readers {
            accounts: None,
            archived,
        };
        if !info.channel.members_only() {
            return Ok(unsealed);
        }
        let seated = crate::queries::members(host.clone(), channel.to_owned()).await?;
        let seats = seated.into_iter().map(|row| row.principal);
        let principals = std::iter::once(info.channel.owner).chain(seats);
        let mut readers = Vec::new();
        for principal in principals {
            let Principal::Account(account) = principal else {
                return Ok(unsealed);
            };
            if !readers.contains(&account) {
                readers.push(account);
            }
        }
        Ok(Readers {
            accounts: Some(readers),
            archived,
        })
    }

    async fn submit(host: &Host, op: Op) -> Sent {
        let asked = host
            .ask::<Submit<::conversations_contract::Contract>>(op)
            .await;
        match asked {
            Ok(Submitted::Applied { .. }) => Sent::Taken,
            Ok(Submitted::Refused { refusal, .. }) => Sent::Refused(refusal),
            Ok(Submitted::InDoubt { .. }) => Sent::Unknown(Error::new(
                view::methods::refusal::NODE_FAILED,
                "no answer came back",
            )),
            Err(fault) => Sent::Unknown(fault),
        }
    }

    async fn landed<T>(
        host: &Host,
        op: Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        host.landed::<::conversations_contract::Contract, T>(op, shown)
            .await
    }
}

pub(crate) type Mls = conversations_sealed::Sealed<Rooms>;
pub(crate) type Held = mls_view::Held<Mls>;
pub(crate) type Slot = mls_view::Slot<Mls>;
