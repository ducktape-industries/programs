//! Typed reads of conversations. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use abi::open::Open;
use chat_contract::{PageRequest, Principal};
use conversations_contract::reread::RowsHeld;
use conversations_contract::{AttachedIn, MsgRow, RowHeld, RowNow, Rows, SomeReactors};
use std::collections::BTreeSet;
use std::rc::Rc;
use view::prelude::*;

use crate::Reactors;

fn page(after: Option<Vec<u8>>, limit: usize) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit as u64),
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

pub(crate) async fn read(host: Host, read: Rows, held: Rc<Held>) -> Result<Page<RowNow>, Error> {
    let mut read = read;
    loop {
        let asked = conversations_contract::ask::Reread {
            read: read.clone(),
            held: held.named.clone(),
        };
        let (root, page) = host.query(asked).await?;
        let shows_none = page.items.is_empty();
        let further = page.next.clone().filter(|_| shows_none);
        match further.and_then(|next| after(read, next)) {
            Some(next) => read = next,
            None => {
                return Ok(Page {
                    root,
                    rows: page.items,
                    next: page.next,
                });
            }
        }
    }
}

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
        Rows::Replies {
            resource,
            root_seq,
            viewer,
            from,
            before,
            page,
        } => Some(Rows::Replies {
            resource,
            root_seq,
            viewer,
            from,
            before,
            page: PageRequest {
                after: Some(next),
                ..page
            },
        }),
        Rows::RepliesFrom {
            resource,
            root_seq,
            viewer,
            from,
            page,
        } => Some(Rows::RepliesFrom {
            resource,
            root_seq,
            viewer,
            from,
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
    held.put(read(host, asked, held.clone()).await?)
}

/// A thread as it opens: its newest replies, or a screenful on each side of the reply it lands on.
pub(crate) struct OpenedThread {
    pub(crate) page: Page<MsgRow>,
    pub(crate) has_newer: bool,
}

pub(crate) async fn opened_thread(
    host: Host,
    (channel_id, root): (String, u64),
    viewer: Vec<Principal>,
    (target, screenful): (u64, usize),
    held: RowsHeld,
) -> Result<OpenedThread, Error> {
    let held = Rc::new(Held::from(held));
    let thread = (channel_id.as_str(), root);
    let before = Some(target).filter(|target| *target > 0);
    let above = replies(thread, viewer.clone(), (0, before), screenful);
    let above = read(host.clone(), above, held.clone());
    if target == 0 {
        return Ok(OpenedThread {
            page: held.put(above.await?)?,
            has_newer: false,
        });
    }
    let below = replies_from(thread, viewer, target, screenful);
    let below = read(host, below, held.clone());
    let (above, below) = futures::try_join!(above, below)?;
    let (mut page, below) = (held.put(above)?, held.put(below)?);
    page.rows.extend(below.rows);
    Ok(OpenedThread {
        page,
        has_newer: below.next.is_some(),
    })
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
    let width = last.saturating_sub(first) + 1;
    let limit = usize::try_from(width).unwrap_or(usize::MAX);
    around(channel_id, first + width / 2, viewer, limit)
}

pub(crate) fn replies(
    (channel_id, root_seq): (&str, u64),
    viewer: Vec<Principal>,
    (from, before): (u64, Option<u64>),
    limit: usize,
) -> Rows {
    Rows::Replies {
        resource: crate::place::resource(channel_id),
        root_seq,
        viewer,
        from,
        before,
        page: page(None, limit),
    }
}

pub(crate) fn replies_from(
    (channel_id, root_seq): (&str, u64),
    viewer: Vec<Principal>,
    from: u64,
    limit: usize,
) -> Rows {
    Rows::RepliesFrom {
        resource: crate::place::resource(channel_id),
        root_seq,
        viewer,
        from,
        page: page(None, limit),
    }
}

pub(crate) fn thread_page(
    channel_id: &str,
    root_seq: u64,
    viewer: Vec<Principal>,
    after: Option<Vec<u8>>,
    limit: usize,
) -> Rows {
    Rows::Thread {
        resource: crate::place::resource(channel_id),
        root_seq,
        viewer,
        page: page(after, limit),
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
    host.query_all(|page| conversations_contract::ask::Emojis { page })
        .await
}

pub(crate) async fn saved(
    host: Host,
    account: u64,
    channel_id: String,
) -> Result<BTreeSet<u64>, Error> {
    let seqs = host
        .query_all(|page| conversations_contract::ask::SavedIn {
            account,
            resource: crate::place::resource(&channel_id),
            page,
        })
        .await?;
    Ok(seqs.into_iter().collect())
}

pub(crate) async fn stored(host: Host) -> Result<conversations_contract::view::Stored, Error> {
    let names = host
        .query_all(|page| conversations_contract::ask::Renamed { page })
        .await?;
    Ok(conversations_contract::view::Stored::of(names))
}

pub(crate) const REACTORS_NAMED: u64 = 20;

const ATTACHED_SHOWN: usize = 20;

pub(crate) fn some_reactors(chosen: Vec<SomeReactors>) -> Reactors {
    let mut reactors = Reactors::new();
    for some in chosen {
        let on = reactors.entry(some.seq).or_default();
        on.insert(some.emoji.clone(), some);
    }
    reactors
}

pub(crate) async fn reactors_page(
    host: Host,
    resource: conversations_contract::Resource,
    seq: u64,
    emoji: String,
    after: Option<Vec<u8>>,
) -> Result<(Vec<Principal>, Option<Vec<u8>>), Error> {
    let asked = conversations_contract::ask::ReactorsOf {
        resource,
        seq,
        emoji,
        page: page(after, REACTORS_NAMED as usize),
    };
    let found = host.query(asked).await?;
    Ok((found.items, found.next))
}

pub(crate) async fn attached_in(
    host: Host,
    resource: conversations_contract::Resource,
    after: Option<Vec<u8>>,
) -> Result<(Vec<AttachedIn>, Option<Vec<u8>>), Error> {
    let asked = conversations_contract::ask::AttachedIn {
        resource,
        page: page(after, ATTACHED_SHOWN),
    };
    let found = host.query(asked).await?;
    let files = found.items.iter().filter_map(Open::read).collect();
    Ok((files, found.next))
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

pub(crate) const MESSAGE_UNAVAILABLE: &str = "message_unavailable";

pub(crate) fn message_unavailable() -> Error {
    let why = says!(
        "The linked message is unavailable.",
        "연결된 메시지를 볼 수 없습니다."
    );
    Error::new(MESSAGE_UNAVAILABLE, why)
}

/// The rows around a message, and the last message of its conversation as they were read, where one
/// is known: rows that hold it are followed by none.
pub(crate) struct Landed {
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) head: Option<u64>,
}

impl Landed {
    fn on(seq: u64, rows: Vec<MsgRow>, head: Option<u64>) -> Result<Self, Error> {
        let is_there = rows.iter().any(|row| row.seq == seq);
        match is_there {
            true => Ok(Self { rows, head }),
            false => Err(message_unavailable()),
        }
    }
}

// The `limit` rows around `seq`, which is one of them.
pub(crate) async fn landing(
    host: Host,
    channel_id: String,
    seq: u64,
    viewer: Vec<Principal>,
    limit: usize,
    held: RowsHeld,
) -> Result<Landed, Error> {
    let rows = around(&channel_id, seq, viewer, limit);
    let rows = once(host.clone(), rows, held);
    let (rows, head) = futures::join!(rows, head(host, &channel_id));
    Landed::on(seq, rows?.rows, head)
}

pub(crate) async fn message_alone(
    host: Host,
    channel_id: String,
    seq: u64,
    viewer: Vec<Principal>,
    held: RowsHeld,
) -> Result<Landed, Error> {
    let rows = around(&channel_id, seq, viewer, 1);
    let rows = once(host, rows, held).await?.rows;
    Landed::on(seq, rows, None)
}

/// What says how far a conversation goes. A part of a resource has no head of its own to ask for.
pub(crate) fn heads(channel_id: &str) -> Option<conversations_contract::ask::Heads> {
    let at = crate::place::address(channel_id);
    (at.anchor.is_empty()).then(|| conversations_contract::ask::Heads {
        resources: vec![at.resource],
    })
}

// Why it is refused is said by the read that stands on it (`Conversation::follow_head`).
async fn head(host: Host, channel_id: &str) -> Option<u64> {
    let heads = host.query(heads(channel_id)?).await.ok()?;
    heads.first().map(|(_, head)| *head)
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
    let screenful = screenful as u64;
    let range = match side {
        Side::Older => (seq.saturating_sub(screenful), seq.saturating_sub(1)),
        Side::Newer => (seq + 1, seq + screenful),
    };
    let rows = span(&channel_id, viewer, range);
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
    let rows = span(&channel_id, viewer, (newest_held + 1, head));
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
