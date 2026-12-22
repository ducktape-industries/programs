//! Typed reads of the chat program. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use crate::ChannelInfo;
use crate::delivered::Outcome;
use chat_contract::{LinkId, MemberRow, PageRequest, Principal, ask};
use conversations_contract::MsgRow;
use conversations_contract::view::Names;
use identity_contract::Ownership;
use std::collections::BTreeMap;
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

pub(crate) async fn accounts(host: Host) -> Result<Vec<identity_contract::Account>, Error> {
    host.query_all(|after| identity_contract::ask::List {
        page: identity_contract::PageRequest {
            after,
            ..identity_contract::PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn narrowed(host: Host) -> Result<Vec<(u64, Ownership)>, Error> {
    host.query_all(|after| identity_contract::ask::Narrowed {
        page: identity_contract::PageRequest {
            after,
            ..identity_contract::PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn link_names(
    host: Host,
    links: std::collections::BTreeSet<::conversations_contract::LinkId>,
) -> Result<BTreeMap<::conversations_contract::LinkId, String>, Error> {
    let mut named = BTreeMap::new();
    for link in links {
        if let Some(row) = host.query(crosspond_contract::ask::Link { link }).await? {
            named.insert(link, row.name);
        }
    }
    Ok(named)
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Accounts {
    pub(crate) accounts: Vec<identity_contract::Account>,
    pub(crate) linked: BTreeMap<::conversations_contract::LinkId, String>,
}

pub(crate) async fn named_accounts(host: Host) -> Result<Accounts, Error> {
    let accounts = accounts(host.clone()).await?;
    let links = Names::from_accounts(accounts.iter().cloned()).links();
    let linked = link_names(host, links).await?;
    Ok(Accounts { accounts, linked })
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
    after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    let asked = page(after, screenful);
    let found = match text.strip_prefix('#') {
        Some(tag) if !tag.is_empty() => {
            let tag = tag.to_owned();
            host.query(conversations_contract::ask::TagSearch {
                tag,
                viewer,
                resource: (channel_id).as_deref().map(chat_contract::room),
                page: asked,
            })
            .await?
        }
        _ => {
            host.query(conversations_contract::ask::TextSearch {
                text,
                viewer,
                resource: (channel_id).as_deref().map(chat_contract::room),
                page: asked,
            })
            .await?
        }
    };
    Ok((found.items, found.next))
}
