//! Typed reads of conversations. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use chat_contract::{PageRequest, PageResponse, Principal};
use conversations_contract::reread::RowsHeld;
use conversations_contract::view::Accounts;
use conversations_contract::{MsgRow, RowNow, Rows};
use identity_contract::Ownership;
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

async fn page_over(
    host: &Host,
    read: Rows,
    held: &RowsHeld,
) -> Result<(Option<MsgRow>, PageResponse<MsgRow>), Error> {
    let asked = conversations_contract::ask::Reread {
        read,
        held: held.named(),
    };
    put_together(host.query(asked).await?, held)
}

pub(crate) fn put_together(
    (root, rows): (Option<RowNow>, PageResponse<RowNow>),
    held: &RowsHeld,
) -> Result<(Option<MsgRow>, PageResponse<MsgRow>), Error> {
    let root = root.map(|root| held.row(root)).transpose()?;
    Ok((root, rows.try_map(|row| held.row(row))?))
}

pub(crate) async fn tagged(
    host: Host,
    tag: String,
    resource: conversations_contract::Resource,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    let found = host
        .query(conversations_contract::ask::TagSearch {
            tag,
            viewer,
            resource: Some(resource),
            page: page(after, screenful),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn emojis(host: Host) -> Result<Vec<conversations_contract::Emoji>, Error> {
    host.query_all(|after| conversations_contract::ask::Emojis { page: every(after) })
        .await
}

pub(crate) async fn stored(host: Host) -> Result<conversations_contract::view::Stored, Error> {
    let names = host
        .query_all(|after| conversations_contract::ask::Renamed { page: every(after) })
        .await?;
    Ok(conversations_contract::view::Stored::of(names))
}

pub(crate) async fn roots(
    host: Host,
    channel_id: String,
    viewer: Vec<Principal>,
    below: Option<u64>,
    limit: usize,
    stored: conversations_contract::view::Stored,
    held: RowsHeld,
) -> Result<(Vec<MsgRow>, bool), Error> {
    let ask = |asked: conversations_contract::ask::Roots| {
        let (host, held) = (&host, &held);
        async move {
            let conversations_contract::ask::Roots { at, viewer, page } = asked;
            let read = Rows::Roots { at, viewer, page };
            Ok(page_over(host, read, held).await?.1)
        }
    };
    let at = crate::place::address(&channel_id);
    let kept = stored.address(&at).root_key();
    let below = below.map(|seq| ::conversations_contract::roots_below(&kept, seq));
    ::conversations_contract::view::roots(ask, at, viewer, below, limit, limit as u64).await
}

pub(crate) const KEPT_ROSTER: &str = "roster";

pub(crate) async fn accounts(host: Host, held: Option<Accounts>) -> Result<Accounts, Error> {
    let links = host.clone();
    Accounts::read(
        move |ask| host.query(ask),
        move |ask| links.query(ask),
        held,
    )
    .await
}

pub(crate) async fn ownerships(host: Host) -> Result<BTreeMap<u64, Ownership>, Error> {
    let narrowed = host
        .query_all(|after| identity_contract::ask::Narrowed {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    Ok(narrowed.into_iter().collect())
}

pub(crate) async fn reactors(
    host: Host,
    channel_id: String,
    seqs: Vec<u64>,
) -> Result<Reactors, Error> {
    Ok(reactors_of(
        host.query(conversations_contract::ask::Reactors {
            resource: crate::place::resource(&channel_id),
            seqs,
        })
        .await?,
    ))
}

pub(crate) fn reactors_of(chosen: Vec<conversations_contract::ReactedBy>) -> Reactors {
    let mut reactors = Reactors::new();
    for chosen in chosen {
        reactors
            .entry(chosen.seq)
            .or_default()
            .insert(chosen.emoji, chosen.by);
    }
    reactors
}

pub(crate) async fn in_timeline(
    host: Host,
    channel_id: String,
    seqs: Vec<u64>,
) -> Result<Vec<u64>, Error> {
    host.query(conversations_contract::ask::InTimelineAt {
        at: crate::place::address(&channel_id),
        seqs,
    })
    .await
}

async fn rows_around(
    host: Host,
    channel_id: &str,
    seq: u64,
    viewer: Vec<Principal>,
    limit: usize,
    held: RowsHeld,
) -> Result<Vec<MsgRow>, Error> {
    let read = Rows::Around {
        at: crate::place::address(channel_id),
        seq,
        viewer,
        page: page(None, limit),
    };
    let (_, rows) = page_over(&host, read, &held).await?;
    Ok(rows.items)
}

// A screenful on each side of `seq`: the pane fills wherever the row is drawn in it.
pub(crate) async fn around(
    host: Host,
    channel_id: String,
    seq: u64,
    viewer: Vec<Principal>,
    screenful: usize,
    held: RowsHeld,
) -> Result<Vec<MsgRow>, Error> {
    let rows = rows_around(host, &channel_id, seq, viewer, 2 * screenful, held).await?;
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
    let nothing = RowsHeld::default();
    let rows = rows_around(host, &channel_id, centre, viewer, screenful, nothing).await?;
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
    held: RowsHeld,
) -> Result<Vec<MsgRow>, Error> {
    let width = usize::try_from(last - first + 1).unwrap_or(usize::MAX);
    let centre = first.midpoint(last);
    let rows = rows_around(host, &channel_id, centre, viewer, width, held).await?;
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
    let centre = newest_held + 1 + missing / 2;
    let width = usize::try_from(missing).unwrap_or(usize::MAX);
    let nothing = RowsHeld::default();
    let rows = rows_around(host, &channel_id, centre, viewer, width, nothing).await?;
    let past = |row: &MsgRow| row.seq > newest_held;
    Ok(sorted(rows.into_iter().filter(past).collect()))
}

pub(crate) fn sorted(mut rows: Vec<MsgRow>) -> Vec<MsgRow> {
    rows.sort_by_key(|row| row.seq);
    rows
}

pub(crate) fn replies_after(
    stored: &conversations_contract::view::Stored,
    channel_id: &str,
    root_seq: u64,
    seq: u64,
) -> Vec<u8> {
    let kept = stored.resource(&crate::place::resource(channel_id));
    ::conversations_contract::replies_after(&kept.key(), root_seq, seq)
}

pub(crate) async fn thread(
    host: Host,
    channel_id: String,
    root_seq: u64,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
    held: RowsHeld,
) -> Result<ThreadPage, Error> {
    let read = Rows::Thread {
        resource: crate::place::resource(&channel_id),
        root_seq,
        viewer,
        page: every(after),
    };
    let (root, replies) = page_over(&host, read, &held).await?;
    Ok(ThreadPage {
        root,
        replies: sorted(replies.items),
        next: replies.next,
    })
}

/// A thread as conversations answers it: its root, a page of its replies and the cursor past them.
pub(crate) struct ThreadPage {
    pub(crate) root: Option<MsgRow>,
    pub(crate) replies: Vec<MsgRow>,
    pub(crate) next: Option<Vec<u8>>,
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
        .query(conversations_contract::ask::TextSearch {
            text,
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
) -> Result<Option<conversations_contract::Holder>, Error> {
    let asked = conversations_contract::ask::Busy {
        resource: crate::place::resource(&channel_id),
        thread,
        for_account,
    };
    host.query(asked).await
}
