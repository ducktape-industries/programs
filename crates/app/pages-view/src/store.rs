//! The reads and writes of pages in the pages program: the pages in each place, a page's blocks
//! and what landed on it since, an edit's op and its frame, pictures from duckfs, and names.
use std::collections::{BTreeMap, BTreeSet};

use pages_contract::{BlockEdit, Listed, PageId, Place};
use view::methods::{BulkStep, Bulked, OpBulk, Submit, Submitted, encode};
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

pub(crate) async fn open(
    host: Host,
    page: PageId,
) -> Result<Option<(pages_contract::Page, Sync)>, Error> {
    let Some(row) = host.query(pages_contract::ask::Page { page }).await? else {
        return Ok(None);
    };
    let blocks = host
        .query_all(|after| pages_contract::ask::Blocks {
            page,
            list: pages_contract::PageRequest {
                after,
                ..pages_contract::PageRequest::every()
            },
        })
        .await?;
    let sync = Sync::of(page, row.seq, Tree::of(blocks));
    Ok(Some((row, sync)))
}

pub(crate) async fn since(
    host: Host,
    page: PageId,
    after: u64,
) -> Result<pages_contract::Since, Error> {
    host.query(pages_contract::ask::Since {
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
    let op = pages_contract::Op::CreatePage {
        page,
        place,
        parent: None,
        title,
    };
    host.ask::<Submit<pages_contract::Contract>>(op).await
}

pub(crate) async fn remove(host: Host, page: PageId) -> Result<Submitted, Error> {
    host.ask::<Submit<pages_contract::Contract>>(pages_contract::Op::RemovePage { page })
        .await
}

pub(crate) async fn edit(
    host: Host,
    page: PageId,
    tag: u64,
    edits: Vec<BlockEdit>,
    makes: Vec<pages_contract::Op>,
) -> Result<Submitted, Error> {
    let edit = pages_contract::Op::Edit { page, tag, edits };
    if makes.is_empty() {
        return host.ask::<Submit<pages_contract::Contract>>(edit).await;
    }
    let steps = makes.iter().chain([&edit]).map(|op| BulkStep {
        target: pages_contract::PROGRAM.to_owned(),
        body: encode(op),
        fills: Vec::new(),
    });
    let steps = steps.collect();
    host.ask::<OpBulk>(steps).await.map(Bulked::submitted)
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
    let (_, entry) = host
        .query(files_contract::ask::Stat { path, at: None })
        .await?;
    let Some(files_contract::Node::File { file, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let object: files_contract::FileObj = abi::decode(&read_blob(&host, &file).await?)
        .map_err(|refusal| view::host::malformed(refusal.sentence))?;
    picture_in_chunks(&host, &object.chunks, view::file_preview::Shows::default()).await
}

pub(crate) async fn name(host: Host, account: u64) -> Result<Option<String>, Error> {
    let profile = host
        .query(identity_contract::ask::Profile { number: account })
        .await?;
    Ok(profile.map(|profile| profile.name))
}

pub(crate) async fn names(
    host: Host,
) -> Result<(Names, conversations_contract::view::Names), Error> {
    let accounts = host
        .query_all(|after| identity_contract::ask::List {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    ::view::store::set(&host, KEPT_ROSTER, Some(&accounts));
    let shown = shown(&accounts);
    let roster = conversations_contract::view::named(accounts, |ask| host.query(ask)).await?;
    Ok((shown, roster))
}

pub(crate) const KEPT_ROSTER: &str = "roster";

pub(crate) fn shown(accounts: &[identity_contract::Account]) -> Names {
    accounts
        .iter()
        .map(|account| (account.number, account.card.name.clone()))
        .collect()
}

pub(crate) async fn kept_names(
    host: Host,
) -> Result<Option<(Names, conversations_contract::view::Names)>, Error> {
    let kept = ::view::store::get::<Vec<identity_contract::Account>>(&host, KEPT_ROSTER).await?;
    Ok(kept.map(|accounts| {
        let shown = shown(&accounts);
        (
            shown,
            conversations_contract::view::Names::from_accounts(accounts),
        )
    }))
}
