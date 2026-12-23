//! The duck:// links the messages of each thread write, newest message first: kept as a message is
//! written, edited and deleted, and noted for the messages kept before that by `IndexThreadLinks`.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, PageRequest, PageResponse, Set};

use crate::message::Mark;
use crate::state::{MESSAGES, RootKey, newest_first};
use crate::{Block, MsgRow};

type Thread = (RootKey, u64);

pub const THREAD_LINKS: Set<(RootKey, u64, u64, String)> = Set::new("thread-link/");
pub const INDEXING: Item<LinksIndexing> = Item::new("thread-links-indexing");

/// How far `IndexThreadLinks` has read the messages.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, PartialEq, Eq)]
pub enum LinksIndexing {
    /// Through the message at this key.
    Through(Vec<u8>),
    /// Every one.
    Done,
}

fn links(blocks: &[Block]) -> BTreeSet<String> {
    let mut links = BTreeSet::new();
    for block in crate::every_block(blocks) {
        let Block::Paragraph(spans) = block else {
            continue;
        };
        for mark in spans.iter().flat_map(|span| &span.marks) {
            let Mark::Link(url) = mark else { continue };
            if ducklink::Link::parse(url).is_ok() {
                links.insert(url.clone());
            }
        }
    }
    links
}

fn thread_of(row: &MsgRow) -> Thread {
    (row.root_key.clone(), row.thread.unwrap_or(row.seq))
}

pub(crate) fn rewrite(ctx: &ExecCtx, before: Option<&[Block]>, row: &MsgRow) {
    let was = before.map(links).unwrap_or_default();
    let now = links(&row.blocks);
    let (root_key, root) = thread_of(row);
    let at = |link: &String| (root_key.clone(), root, newest_first(row.seq), link.clone());
    for link in was.difference(&now) {
        THREAD_LINKS.remove(ctx, &at(link));
    }
    for link in now.difference(&was) {
        THREAD_LINKS.insert(ctx, &at(link));
    }
}

pub(crate) fn in_thread(
    ctx: &QueryCtx,
    root_key: &str,
    root: u64,
    page: &PageRequest,
) -> Result<PageResponse<(u64, String)>, Error> {
    let thread = (root_key.to_owned(), root);
    let page = THREAD_LINKS.range_of(ctx, &thread, page)?;
    Ok(page.map(|(_, _, newest, link)| (newest_first(newest), link)))
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    match index_page(ctx, limit)? {
        true => crate::retired::next_block(ctx, &crate::Op::IndexThreadLinks { limit }),
        false => Ok(()),
    }
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("noting threads' links needs a nonzero page limit"));
    }
    let through = match INDEXING.get(ctx)? {
        Some(LinksIndexing::Done) => return Ok(false),
        Some(LinksIndexing::Through(key)) => Some(key),
        None => None,
    };
    let batch = MESSAGES.batch(ctx, through.as_deref(), limit)?;
    for (_, kept) in batch.rows {
        rewrite(ctx, None, &kept.row());
    }
    match batch.next {
        Some(key) => {
            INDEXING.put(ctx, &LinksIndexing::Through(key));
            Ok(true)
        }
        None => {
            INDEXING.put(ctx, &LinksIndexing::Done);
            Ok(false)
        }
    }
}
