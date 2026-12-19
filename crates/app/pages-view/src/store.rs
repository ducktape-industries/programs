//! The reads and writes of pages in the pages program: the pages in each place, a page's blocks
//! and what landed on it since, an edit's op and its frame, pictures from duckfs, and names.
use std::collections::{BTreeMap, BTreeSet};

use pages::{BlockEdit, Listed, PageId, Place};
use view::methods::{ChainTx, Submit, Submitted, TxAsk, TxRef};
use view::pictures::{picture_in_chunks, read_blob};
use view::prelude::*;

use crate::inline::Names;
use crate::sync::{Sync, Tree};

pub(crate) use view::pictures::Picture;

/// One page in a place's tree, in reading order: the page the workspace files it under, how deep
/// it sits, its title and whether pages sit under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) page: PageId,
    pub(crate) parent: Option<PageId>,
    pub(crate) depth: usize,
    pub(crate) title: String,
    pub(crate) has_children: bool,
}

/// `listed` (in id order) as a tree: each page under the page `parent_of` names when that page is
/// listed too, else at the top in id order; the pages under one page in the order `order_of` gives
/// once it is read, the rest after them in id order.
pub(crate) fn in_reading_order(
    listed: &[Listed],
    parent_of: impl Fn(PageId) -> Option<PageId>,
    order_of: impl Fn(PageId) -> Option<Vec<PageId>>,
) -> Vec<Found> {
    let known: BTreeSet<PageId> = listed.iter().map(|listed| listed.page.id).collect();
    let parent = |page: PageId| parent_of(page).filter(|parent| known.contains(parent));
    let mut under: BTreeMap<Option<PageId>, Vec<Listed>> = BTreeMap::new();
    for listed in listed {
        under
            .entry(parent(listed.page.id))
            .or_default()
            .push(listed.clone());
    }
    for (above, pages) in under.iter_mut() {
        let Some(order) = above.and_then(&order_of) else {
            continue;
        };
        pages.sort_by_key(|listed| {
            let at = order.iter().position(|page| *page == listed.page.id);
            (at.unwrap_or(order.len()), listed.page.id)
        });
    }
    let mut found = Vec::new();
    let mut stack: Vec<(Listed, usize)> = under
        .remove(&None)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .map(|listed| (listed, 0))
        .collect();
    while let Some((listed, depth)) = stack.pop() {
        let children = under.remove(&Some(listed.page.id)).unwrap_or_default();
        let has_children = !children.is_empty();
        stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
        found.push(Found {
            page: listed.page.id,
            parent: parent(listed.page.id),
            depth,
            title: listed.title,
            has_children,
        });
    }
    found
}

pub(crate) async fn open(host: Host, page: PageId) -> Result<Option<(pages::Page, Sync)>, Error> {
    let Some(row) = host.query(pages::ask::Page { page }).await? else {
        return Ok(None);
    };
    let blocks = host
        .query_all(|after| pages::ask::Blocks {
            page,
            list: pages::PageRequest {
                after,
                ..pages::PageRequest::every()
            },
        })
        .await?;
    let sync = Sync::of(page, row.seq, Tree::of(blocks));
    Ok(Some((row, sync)))
}

pub(crate) async fn since(host: Host, page: PageId, after: u64) -> Result<pages::Since, Error> {
    host.query(pages::ask::Since {
        page,
        after,
        limit: None,
    })
    .await
}

pub(crate) async fn make(
    host: Host,
    page: PageId,
    place: Place,
    title: String,
) -> Result<Submitted, Error> {
    let op = pages::Op::CreatePage {
        page,
        place,
        parent: None,
        title,
    };
    host.ask::<Submit<pages::Pages>>(op).await
}

pub(crate) async fn remove(host: Host, page: PageId) -> Result<Submitted, Error> {
    host.ask::<Submit<pages::Pages>>(pages::Op::RemovePage { page })
        .await
}

pub(crate) async fn edit(
    host: Host,
    page: PageId,
    tag: u64,
    edits: Vec<BlockEdit>,
) -> Result<Submitted, Error> {
    let op = pages::Op::Edit { page, tag, edits };
    host.ask::<Submit<pages::Pages>>(op).await
}

pub(crate) async fn landed(host: Host, frame: [u8; 32]) -> Result<Option<bool>, Error> {
    let located = host
        .ask::<ChainTx>(TxAsk {
            tx: TxRef::Hash(frame),
            most: 1,
        })
        .await?;
    Ok(located.map(|located| {
        let outcome = located.tx.receipt.map(|receipt| receipt.outcome);
        matches!(outcome, Some(view::methods::Outcome::Applied { .. }))
    }))
}

pub(crate) async fn random(host: Host) -> Result<u64, Error> {
    let bytes = host.ask::<view::methods::HostRandom>(8).await?;
    let mut word = [0u8; 8];
    for (at, byte) in bytes.into_iter().take(8).enumerate() {
        word[at] = byte;
    }
    Ok(u64::from_le_bytes(word))
}

pub(crate) async fn picture(host: Host, path: String) -> Result<Option<Picture>, Error> {
    let (_, entry) = host.query(files::ask::Stat { path, at: None }).await?;
    let Some(files::Node::File { file, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let object: files::FileObj = abi::decode(&read_blob(&host, &file).await?)
        .map_err(|refusal| view::host::malformed(refusal.sentence))?;
    picture_in_chunks(&host, &object.chunks, view::file_preview::Shows::default()).await
}

pub(crate) async fn name(host: Host, account: u64) -> Result<Option<String>, Error> {
    let profile = host
        .query(identity::ask::Profile { number: account })
        .await?;
    Ok(profile.map(|profile| profile.name))
}

pub(crate) async fn names(host: Host) -> Result<(Names, conversations::view::Names), Error> {
    let accounts = host
        .query_all(|after| identity::ask::List {
            page: identity::PageRequest {
                after,
                ..identity::PageRequest::every()
            },
        })
        .await?;
    ::view::store::set(&host, KEPT_ROSTER, Some(&accounts));
    let shown = shown(&accounts);
    let roster = conversations::view::named(accounts, |ask| host.query(ask)).await?;
    Ok((shown, roster))
}

pub(crate) const KEPT_ROSTER: &str = "roster";

pub(crate) fn shown(accounts: &[identity::Account]) -> Names {
    accounts
        .iter()
        .map(|account| (account.number, account.card.name.clone()))
        .collect()
}

pub(crate) async fn kept_names(
    host: Host,
) -> Result<Option<(Names, conversations::view::Names)>, Error> {
    let kept = ::view::store::get::<Vec<identity::Account>>(&host, KEPT_ROSTER).await?;
    Ok(kept.map(|accounts| {
        let shown = shown(&accounts);
        (shown, conversations::view::Names::from_accounts(accounts))
    }))
}
