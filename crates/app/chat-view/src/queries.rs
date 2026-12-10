//! Typed reads of the chat program. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use crate::ChannelInfo;
use chat::{MemberRow, PageRequest, Principal, ask};
use conversations::MsgRow;
use conversations::view::Names;
use identity::Ownership;
use std::collections::BTreeMap;
use view::prelude::*;

use crate::Reactors;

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

pub(crate) async fn emojis(host: Host) -> Result<Vec<conversations::Emoji>, Error> {
    host.query_all(|after| conversations::ask::Emojis { page: every(after) })
        .await
}

pub(crate) async fn stored(host: Host) -> Result<conversations::view::Stored, Error> {
    let names = host
        .query_all(|after| conversations::ask::Renamed { page: every(after) })
        .await?;
    Ok(conversations::view::Stored::of(names))
}

pub(crate) async fn roots(
    host: Host,
    channel_id: String,
    viewer: Vec<Principal>,
    below: Option<u64>,
    limit: usize,
    stored: conversations::view::Stored,
) -> Result<(Vec<MsgRow>, bool), Error> {
    let ask = move |ask| host.query(ask);
    let at = crate::place::address(&channel_id);
    let kept = stored.address(&at).root_key();
    let below = below.map(|seq| ::conversations::roots_below(&kept, seq));
    ::conversations::view::roots(ask, at, viewer, below, limit, limit as u64).await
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

pub(crate) async fn reactors(
    host: Host,
    channel_id: String,
    seqs: Vec<u64>,
) -> Result<Reactors, Error> {
    Ok(reactors_of(
        host.query(conversations::ask::Reactors {
            resource: crate::place::resource(&channel_id),
            seqs,
        })
        .await?,
    ))
}

pub(crate) fn reactors_of(chosen: Vec<conversations::ReactedBy>) -> Reactors {
    let mut reactors = Reactors::new();
    for chosen in chosen {
        reactors
            .entry(chosen.seq)
            .or_default()
            .insert(chosen.emoji, chosen.by);
    }
    reactors
}

pub(crate) async fn deliveries(
    host: Host,
    channel_id: String,
    linked: Option<bool>,
    message_ids: Vec<String>,
) -> Result<(bool, crate::state::Deliveries), Error> {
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
        return Ok((false, Default::default()));
    }
    let told = host
        .query(ask::Deliveries {
            channel_id,
            message_ids,
        })
        .await?;
    Ok((true, told.into_iter().collect()))
}

pub(crate) async fn in_timeline(
    host: Host,
    channel_id: String,
    seqs: Vec<u64>,
) -> Result<Vec<u64>, Error> {
    host.query(conversations::ask::InTimelineAt {
        at: crate::place::address(&channel_id),
        seqs,
    })
    .await
}

// A screenful on each side of `seq`: the pane fills wherever the row is drawn in it.
pub(crate) async fn around(
    host: Host,
    channel_id: String,
    seq: u64,
    viewer: Vec<Principal>,
    screenful: usize,
) -> Result<Vec<MsgRow>, Error> {
    let rows = host
        .query(conversations::ask::MessagesAroundAt {
            at: crate::place::address(&channel_id),
            seq,
            viewer,
            page: page(None, 2 * screenful),
        })
        .await?;
    let present = rows.iter().any(|row| row.seq == seq);
    if !present {
        return Err(Error::new(
            "message_unavailable",
            "The linked message is unavailable.",
        ));
    }
    Ok(sorted(rows))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    Older,
    Newer,
}

pub(crate) async fn beside(
    host: Host,
    channel_id: String,
    seq: u64,
    side: Side,
    viewer: Vec<Principal>,
    screenful: usize,
) -> Result<Vec<MsgRow>, Error> {
    let half = screenful as u64 / 2;
    let centre = match side {
        Side::Older => seq.saturating_sub(half + 1),
        Side::Newer => seq.saturating_add(half + 1),
    };
    let rows = host
        .query(conversations::ask::MessagesAroundAt {
            at: crate::place::address(&channel_id),
            seq: centre,
            viewer,
            page: page(None, screenful),
        })
        .await?;
    let past = |row: &MsgRow| match side {
        Side::Older => row.seq < seq,
        Side::Newer => row.seq > seq,
    };
    Ok(sorted(rows.into_iter().filter(past).collect()))
}

pub(crate) async fn span(
    host: Host,
    channel_id: String,
    (first, last): (u64, u64),
    viewer: Vec<Principal>,
) -> Result<Vec<MsgRow>, Error> {
    let width = usize::try_from(last - first + 1).unwrap_or(usize::MAX);
    let rows = host
        .query(conversations::ask::MessagesAroundAt {
            at: crate::place::address(&channel_id),
            seq: first.midpoint(last),
            viewer,
            page: page(None, width),
        })
        .await?;
    let held = |row: &MsgRow| (first..=last).contains(&row.seq);
    Ok(sorted(rows.into_iter().filter(held).collect()))
}

pub(crate) async fn newer(
    host: Host,
    channel_id: String,
    (newest_held, head): (u64, u64),
    viewer: Vec<Principal>,
) -> Result<Vec<MsgRow>, Error> {
    let missing = head.saturating_sub(newest_held);
    let rows = host
        .query(conversations::ask::MessagesAroundAt {
            at: crate::place::address(&channel_id),
            seq: newest_held + 1 + missing / 2,
            viewer,
            page: page(None, usize::try_from(missing).unwrap_or(usize::MAX)),
        })
        .await?;
    let past = |row: &MsgRow| row.seq > newest_held;
    Ok(sorted(rows.into_iter().filter(past).collect()))
}

pub(crate) fn sorted(mut rows: Vec<MsgRow>) -> Vec<MsgRow> {
    rows.sort_by_key(|row| row.seq);
    rows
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

pub(crate) fn replies_after(
    stored: &conversations::view::Stored,
    channel_id: &str,
    root_seq: u64,
    seq: u64,
) -> Vec<u8> {
    let kept = stored.resource(&crate::place::resource(channel_id));
    ::conversations::replies_after(&kept.key(), root_seq, seq)
}

pub(crate) async fn thread(
    host: Host,
    channel_id: String,
    root_seq: u64,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    let (_root, replies) = host
        .query(conversations::ask::Thread {
            resource: crate::place::resource(&channel_id),
            root_seq,
            viewer,
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    Ok((sorted(replies.items), replies.next))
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

pub(crate) async fn text_hits(
    host: Host,
    text: String,
    channel_id: String,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    let found = host
        .query(conversations::ask::TextSearch {
            text,
            viewer,
            resource: Some(crate::place::resource(&channel_id)),
            page: page(after, screenful),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn tagged(
    host: Host,
    tag: String,
    channel_id: String,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    let found = host
        .query(conversations::ask::TagSearch {
            tag,
            viewer,
            resource: Some(crate::place::resource(&channel_id)),
            page: page(after, screenful),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn busy(
    host: Host,
    channel_id: String,
    thread: Option<u64>,
    for_account: u64,
) -> Result<Option<conversations::Holder>, Error> {
    let asked = conversations::ask::Busy {
        resource: crate::place::resource(&channel_id),
        thread,
        for_account,
    };
    host.query(asked).await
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
