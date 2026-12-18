//! Typed reads of the chat program. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use crate::ChannelInfo;
use chat::{LinkId, MemberRow, PageRequest, Principal, ask};
use conversations::MsgRow;
use conversations::view::Names;
use identity::Ownership;
use std::collections::{BTreeMap, BTreeSet};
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

pub(crate) async fn channels(host: Host) -> Result<Vec<ChannelInfo>, Error> {
    let every = host
        .query_all(|after| ask::Channels { page: every(after) })
        .await?;
    crate::notifier::listed(&host, every).await
}

pub(crate) async fn stored(host: Host) -> Result<conversations::view::Stored, Error> {
    let names = host
        .query_all(|after| conversations::ask::Renamed { page: every(after) })
        .await?;
    Ok(conversations::view::Stored::of(names))
}

pub(crate) async fn roster(host: Host) -> Result<Names, Error> {
    let links = host.clone();
    ::conversations::view::roster(move |ask| host.query(ask), move |ask| links.query(ask)).await
}

pub(crate) async fn accounts(host: Host) -> Result<Vec<identity::Account>, Error> {
    host.query_all(|after| identity::ask::List {
        page: identity::PageRequest {
            after,
            ..identity::PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn narrowed(host: Host) -> Result<Vec<(u64, Ownership)>, Error> {
    host.query_all(|after| identity::ask::Narrowed {
        page: identity::PageRequest {
            after,
            ..identity::PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn link_names(
    host: Host,
    links: std::collections::BTreeSet<::conversations::LinkId>,
) -> Result<BTreeMap<::conversations::LinkId, String>, Error> {
    let mut named = BTreeMap::new();
    for link in links {
        if let Some(row) = host.query(crosspond::ask::Link { link }).await? {
            named.insert(link, row.name);
        }
    }
    Ok(named)
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Accounts {
    pub(crate) accounts: Vec<identity::Account>,
    pub(crate) linked: BTreeMap<::conversations::LinkId, String>,
}

impl Accounts {
    pub(crate) fn links_known(&self) -> bool {
        let names = Names::from_accounts(self.accounts.iter().cloned());
        names
            .links()
            .iter()
            .all(|link| self.linked.contains_key(link))
    }
}

pub(crate) async fn named_accounts(
    host: Host,
    mut linked: BTreeMap<::conversations::LinkId, String>,
) -> Result<Accounts, Error> {
    let accounts = accounts(host.clone()).await?;
    let links = Names::from_accounts(accounts.iter().cloned()).links();
    linked.retain(|link, _| links.contains(link));
    let unknown = links
        .into_iter()
        .filter(|link| !linked.contains_key(link))
        .collect();
    linked.extend(link_names(host, unknown).await?);
    Ok(Accounts { accounts, linked })
}

/// The posts a linked room sent on: what became of each, the link it went over, new links' names.
pub(crate) struct Deliveries {
    pub(crate) told: Vec<(String, chat::PeerDelivery)>,
    pub(crate) over: Vec<(String, LinkId)>,
    pub(crate) named: BTreeMap<LinkId, String>,
}

pub(crate) async fn deliveries(
    host: Host,
    channel_id: String,
    linked: Option<bool>,
    message_ids: Vec<String>,
    named: BTreeSet<LinkId>,
) -> Result<Option<Deliveries>, Error> {
    let linked = match linked {
        Some(linked) => linked,
        None => {
            let peer = ask::Peer {
                channel_id: channel_id.clone(),
            };
            host.query(peer).await?.is_some()
        }
    };
    if !linked {
        return Ok(None);
    }
    let told = host
        .query(ask::Deliveries {
            channel_id: channel_id.clone(),
            message_ids,
        })
        .await?;
    let sent: Vec<String> = told.iter().map(|(message, _)| message.clone()).collect();
    let over = match sent.is_empty() {
        true => Vec::new(),
        false => {
            let asked = ask::DeliveredOver {
                channel_id,
                message_ids: sent,
            };
            host.query(asked).await?
        }
    };
    let links = over.iter().map(|(_, link)| *link);
    let unnamed = links.filter(|link| !named.contains(link)).collect();
    let named = link_names(host, unnamed).await?;
    Ok(Some(Deliveries { told, over, named }))
}

pub(crate) async fn listening(host: Host, account: u64) -> Result<Vec<String>, Error> {
    let rooms = host
        .query_all(|after| conversations::ask::Listening {
            account,
            page: every(after),
        })
        .await?;
    Ok(rooms_of(rooms))
}

// The rooms `account` wrote in.
pub(crate) async fn posted_in(host: Host, account: u64) -> Result<Vec<String>, Error> {
    let rooms = host
        .query_all(|after| conversations::ask::PostedIn {
            account,
            page: every(after),
        })
        .await?;
    Ok(rooms_of(rooms))
}

pub(crate) async fn seated(
    host: Host,
    principal: Principal,
    channel_ids: Vec<String>,
) -> Result<Vec<String>, Error> {
    host.query(ask::Seated {
        principal,
        channel_ids,
    })
    .await
}

pub(crate) async fn member_counts(host: Host, channel_ids: Vec<String>) -> Result<Vec<u64>, Error> {
    host.query(ask::MemberCounts { channel_ids }).await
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
            host.query(conversations::ask::TagSearch {
                tag,
                viewer,
                resource: (channel_id).as_deref().map(chat::room),
                page: asked,
            })
            .await?
        }
        _ => {
            host.query(conversations::ask::TextSearch {
                text,
                viewer,
                resource: (channel_id).as_deref().map(chat::room),
                page: asked,
            })
            .await?
        }
    };
    Ok((found.items, found.next))
}

fn rooms_of(resources: Vec<conversations::Resource>) -> Vec<String> {
    (resources.iter())
        .filter_map(|room| chat::room_of(&room.key()))
        .collect()
}

pub(crate) fn account_put(
    rows: &mut Vec<identity::Account>,
    number: u64,
    read: Option<identity::Account>,
) -> bool {
    match (rows.binary_search_by_key(&number, |row| row.number), read) {
        (Ok(at), Some(read)) if rows[at] == read => false,
        (Ok(at), Some(read)) => {
            rows[at] = read;
            true
        }
        (Ok(at), None) => {
            rows.remove(at);
            true
        }
        (Err(at), Some(read)) => {
            rows.insert(at, read);
            true
        }
        (Err(_), None) => false,
    }
}
