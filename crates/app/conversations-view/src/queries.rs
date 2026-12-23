//! Typed reads of conversations. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use chat_contract::{PageRequest, Principal};
use conversations_contract::reread::RowsHeld;
use conversations_contract::view::Names;
use conversations_contract::{MsgRow, RowHeld, RowNow, Rows};
use identity_contract::Ownership;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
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

/// Rows a reader still has, each named once however often a question over them is asked.
pub(crate) struct Held {
    rows: RowsHeld,
    named: Vec<RowHeld>,
}

impl From<RowsHeld> for Held {
    fn from(rows: RowsHeld) -> Self {
        let named = rows.named();
        Held { rows, named }
    }
}

/// Messages as conversations answers them: a thread's root, the rows and the cursor past them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page<Row> {
    pub(crate) root: Option<Row>,
    pub(crate) rows: Vec<Row>,
    pub(crate) next: Option<Vec<u8>>,
}

impl Held {
    pub(crate) fn put(&self, page: Page<RowNow>) -> Result<Page<MsgRow>, Error> {
        let row = |now| self.rows.row(now);
        let rows = (page.rows.into_iter())
            .map(row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            root: page.root.map(row).transpose()?,
            rows: sorted(rows),
            next: page.next,
        })
    }
}

pub(crate) async fn read(
    host: Host,
    mut read: Rows,
    held: Rc<Held>,
    pages: usize,
) -> Result<Page<RowNow>, Error> {
    let mut whole = Page {
        root: None,
        rows: Vec::new(),
        next: None,
    };
    let mut left = pages;
    while left > 0 {
        let asked = conversations_contract::ask::Reread {
            read: read.clone(),
            held: held.named.clone(),
        };
        let (root, page) = host.query(asked).await?;
        let shows_some = !page.items.is_empty();
        left -= usize::from(shows_some);
        whole.root = root;
        whole.rows.extend(page.items);
        whole.next = page.next;
        let Some(next) = whole.next.clone().and_then(|next| after(read, next)) else {
            break;
        };
        read = next;
    }
    Ok(whole)
}

// The page past `next`. A page may show nothing and go on, where a reader blocks everyone in it.
fn after(read: Rows, next: Vec<u8>) -> Option<Rows> {
    match read {
        Rows::Thread {
            resource,
            root_seq,
            viewer,
            page,
        } => Some(Rows::Thread {
            resource,
            root_seq,
            viewer,
            page: PageRequest {
                after: Some(next),
                ..page
            },
        }),
        Rows::Between {
            at, viewer, limit, ..
        } => Some(Rows::Roots {
            at,
            viewer,
            page: PageRequest {
                after: Some(next),
                limit: Some(limit),
            },
        }),
        Rows::Roots { at, viewer, page } => Some(Rows::Roots {
            at,
            viewer,
            page: PageRequest {
                after: Some(next),
                ..page
            },
        }),
        Rows::Around { .. } => None,
    }
}

pub(crate) async fn once(host: Host, asked: Rows, held: RowsHeld) -> Result<Page<MsgRow>, Error> {
    let held = Rc::new(Held::from(held));
    held.put(read(host, asked, held.clone(), 1).await?)
}

pub(crate) fn timeline(
    channel_id: &str,
    viewer: Vec<Principal>,
    (from, before): (u64, Option<u64>),
    limit: usize,
) -> Rows {
    Rows::Between {
        at: crate::place::address(channel_id),
        viewer,
        from,
        before,
        limit: limit as u64,
    }
}

pub(crate) fn around(channel_id: &str, seq: u64, viewer: Vec<Principal>, limit: usize) -> Rows {
    Rows::Around {
        at: crate::place::address(channel_id),
        seq,
        viewer,
        page: page(None, limit),
    }
}

pub(crate) fn span(channel_id: &str, viewer: Vec<Principal>, (first, last): (u64, u64)) -> Rows {
    let width = usize::try_from(last - first + 1).unwrap_or(usize::MAX);
    around(channel_id, first.midpoint(last), viewer, width)
}

pub(crate) fn thread_page(
    channel_id: &str,
    root_seq: u64,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
) -> Rows {
    Rows::Thread {
        resource: crate::place::resource(channel_id),
        root_seq,
        viewer,
        page: every(after),
    }
}

pub(crate) async fn tagged(
    host: Host,
    tag: String,
    resource: conversations_contract::Resource,
    viewer: Vec<Principal>,
    mut after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    loop {
        let found = host
            .query(conversations_contract::ask::TagSearch {
                tag: tag.clone(),
                viewer: viewer.clone(),
                resource: Some(resource.clone()),
                page: page(after, screenful),
            })
            .await?;
        let shows_some = !found.items.is_empty();
        if shows_some || found.next.is_none() {
            return Ok((found.items, found.next));
        }
        after = found.next;
    }
}

pub(crate) async fn reports(
    host: Host,
    after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<conversations_contract::ReportRow>, Option<Vec<u8>>), Error> {
    let page = page(after, screenful);
    let found = host
        .query(conversations_contract::ask::Reports { page })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn emojis(host: Host) -> Result<Vec<conversations_contract::Emoji>, Error> {
    host.query_all(|after| conversations_contract::ask::Emojis { page: every(after) })
        .await
}

pub(crate) async fn saved(
    host: Host,
    account: u64,
    channel_id: String,
) -> Result<BTreeSet<u64>, Error> {
    let seqs = host
        .query_all(|after| conversations_contract::ask::SavedIn {
            account,
            resource: crate::place::resource(&channel_id),
            page: every(after),
        })
        .await?;
    Ok(seqs.into_iter().collect())
}

pub(crate) async fn stored(host: Host) -> Result<conversations_contract::view::Stored, Error> {
    let names = host
        .query_all(|after| conversations_contract::ask::Renamed { page: every(after) })
        .await?;
    Ok(conversations_contract::view::Stored::of(names))
}

pub(crate) const KEPT_ROSTER: &str = "roster";

/// Every account identity lists, and what each is called here.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Roster {
    pub(crate) accounts: Vec<identity_contract::Account>,
    pub(crate) names: Names,
}

pub(crate) async fn roster(host: Host) -> Result<Roster, Error> {
    let accounts = host
        .query_all(|after| identity_contract::ask::List {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let links = host.clone();
    let names =
        ::conversations_contract::view::named(accounts.clone(), move |ask| links.query(ask))
            .await?;
    let names = mention_view::pictured(names, |ask| host.query(ask)).await;
    Ok(Roster { accounts, names })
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

pub(crate) async fn statuses(host: Host) -> Result<BTreeMap<u64, String>, Error> {
    let standing = host
        .query_all(|after| identity_contract::ask::Statuses {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let said = |stated: identity_contract::Stated| (stated.account, stated.status.text);
    let stated = standing.into_iter().filter_map(|stated| stated.read());
    Ok(stated.map(said).collect())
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

// A screenful on each side of `seq`: the pane fills wherever the row is drawn in it.
pub(crate) async fn landing(
    host: Host,
    channel_id: String,
    seq: u64,
    viewer: Vec<Principal>,
    screenful: usize,
    held: RowsHeld,
) -> Result<Vec<MsgRow>, Error> {
    let rows = around(&channel_id, seq, viewer, 2 * screenful);
    let rows = once(host, rows, held).await?.rows;
    let present = rows.iter().any(|row| row.seq == seq);
    if !present {
        return Err(Error::new(
            "message_unavailable",
            "The linked message is unavailable.",
        ));
    }
    Ok(rows)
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
    let rows = around(&channel_id, centre, viewer, screenful);
    let rows = once(host, rows, RowsHeld::default()).await?.rows;
    let past = |row: &MsgRow| match side {
        Side::Older => row.seq < seq,
        Side::Newer => row.seq > seq,
    };
    Ok(rows.into_iter().filter(past).collect())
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
    let rows = around(&channel_id, centre, viewer, width);
    let rows = once(host, rows, RowsHeld::default()).await?.rows;
    let past = |row: &MsgRow| row.seq > newest_held;
    Ok(rows.into_iter().filter(past).collect())
}

fn sorted(mut rows: Vec<MsgRow>) -> Vec<MsgRow> {
    rows.sort_by_key(|row| row.seq);
    rows
}

pub(crate) async fn text_hits(
    host: Host,
    text: String,
    channel_id: String,
    viewer: Vec<Principal>,
    mut after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<MsgRow>, Option<Vec<u8>>), Error> {
    loop {
        let found = host
            .query(conversations_contract::ask::TextSearch {
                text: text.clone(),
                viewer: viewer.clone(),
                resource: Some(crate::place::resource(&channel_id)),
                page: page(after, screenful),
            })
            .await?;
        let shows_some = !found.items.is_empty();
        if shows_some || found.next.is_none() {
            return Ok((found.items, found.next));
        }
        after = found.next;
    }
}
