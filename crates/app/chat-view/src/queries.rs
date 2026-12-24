//! Typed reads of the chat program. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use crate::ChannelInfo;
use crate::delivered::Outcome;
use chat_contract::{LinkId, MemberRow, PageRequest, Principal, ask};
use conversations_contract::MsgRow;
use std::collections::{BTreeMap, BTreeSet};
use view::accounts::Names;
use view::prelude::*;

fn page(after: Option<Vec<u8>>, limit: usize) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit as u64),
    }
}

// Every row of a listing in one answer: no limit is the program's own "every row".
fn every(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        ..PageRequest::every()
    }
}

pub(crate) async fn channels(
    host: Host,
    reader: Option<Principal>,
) -> Result<Vec<ChannelInfo>, Error> {
    let listed = host.query_all(|after| ask::Rooms {
        reader: reader.clone(),
        page: every(after),
        heads: false,
    });
    Ok(crate::listed::rooms(listed.await?))
}

pub(crate) async fn link_names(
    host: Host,
    links: BTreeSet<LinkId>,
) -> Result<BTreeMap<LinkId, String>, Error> {
    let mut named = BTreeMap::new();
    for link in links {
        if let Some(row) = host.query(crosspond_contract::ask::Link { link }).await? {
            named.insert(link, row.name);
        }
    }
    Ok(named)
}

/// Whom direct rooms are with: accounts here, and users of linked networks.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Peers {
    here: BTreeSet<u64>,
    afar: BTreeSet<(LinkId, u64)>,
}

impl Peers {
    pub(crate) fn of<'a>(mine: u64, rooms: impl IntoIterator<Item = &'a ChannelInfo>) -> Peers {
        let mut peers = Peers::default();
        for info in rooms {
            let room = info.channel.id.as_str();
            peers.here.extend(crate::names::dm_peer_of(mine, room));
            let afar = chat_contract::foreign_dm_peers(room);
            let afar = afar.filter(|(account, _, _)| *account == mine);
            peers
                .afar
                .extend(afar.map(|(_, link, theirs)| (link, theirs)));
        }
        peers
    }

    pub(crate) async fn names(self, host: Host) -> Result<Names, Error> {
        let mut peers = self.here;
        for (link, account) in self.afar {
            let asked = identity_contract::ask::OfForeign { link, account };
            peers.extend(host.query(asked).await?);
        }
        view::accounts::named(&host, peers).await
    }
}

pub(crate) async fn managed(host: Host, by: u64) -> Result<Vec<u64>, Error> {
    let managed = host.query_all(|after| identity_contract::ask::Managed {
        by,
        page: identity_contract::PageRequest {
            after,
            ..identity_contract::PageRequest::every()
        },
    });
    let acts = |account: &identity_contract::Account| {
        matches!(
            account.kind(),
            identity_contract::Kind::Program {
                standing: identity_contract::Standing::Active,
                ..
            }
        )
    };
    let managed = managed.await?.into_iter().filter(acts);
    Ok(managed.map(|account| account.number).collect())
}

pub(crate) fn spoken_by_room(
    spoken: Vec<(conversations_contract::Resource, u64)>,
) -> BTreeMap<String, u64> {
    let rooms = spoken.into_iter();
    rooms
        .filter_map(|(room, time)| Some((chat_contract::room_of(&room.key())?, time)))
        .collect()
}

pub(crate) async fn deliveries(
    host: Host,
    channel_id: String,
    message_ids: Vec<String>,
) -> Result<BTreeMap<String, Outcome>, Error> {
    let asked = ask::Deliveries {
        channel_id: channel_id.clone(),
        message_ids,
    };
    let told = host.query(asked).await?;
    if told.is_empty() {
        return Ok(BTreeMap::new());
    }
    let asked = ask::DeliveredOver {
        channel_id,
        message_ids: told.iter().map(|(message, _)| message.clone()).collect(),
    };
    let over: BTreeMap<String, LinkId> = host.query(asked).await?.into_iter().collect();
    let named = link_names(host, over.values().copied().collect()).await?;
    let outcomes = told.into_iter().map(|(message, delivery)| {
        let over = over.get(&message).and_then(|link| named.get(link)).cloned();
        (message, Outcome { delivery, over })
    });
    Ok(outcomes.collect())
}

pub(crate) async fn members(host: Host, channel_id: String) -> Result<Vec<MemberRow>, Error> {
    if !crate::place::is_room(&channel_id) {
        return Ok(Vec::new());
    }
    host.query_all(|after| ask::Members {
        channel_id: channel_id.clone(),
        page: every(after),
    })
    .await
}

pub(crate) async fn search_hits(
    host: Host,
    text: String,
    channel_id: Option<String>,
    viewer: Vec<Principal>,
    mut after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    let resource = channel_id.as_deref().map(chat_contract::room);
    let tag = text.strip_prefix('#').filter(|tag| !tag.is_empty());
    loop {
        let (viewer, resource) = (viewer.clone(), resource.clone());
        let asked = page(after, screenful);
        let found = match tag {
            Some(tag) => {
                host.query(conversations_contract::ask::TagSearch {
                    tag: tag.to_owned(),
                    viewer,
                    resource,
                    page: asked,
                })
                .await?
            }
            None => {
                host.query(conversations_contract::ask::TextSearch {
                    text: text.clone(),
                    viewer,
                    resource,
                    page: asked,
                })
                .await?
            }
        };
        let is_shown = !found.items.is_empty() || found.next.is_none();
        if is_shown {
            return Ok((found.items, found.next));
        }
        after = found.next;
    }
}
