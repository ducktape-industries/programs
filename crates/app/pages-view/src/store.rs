//! The reads and writes of pages in the pages program: the pages in each place, a page's blocks
//! and what landed on it since, an edit's op and its frame, pictures from duckfs, and names.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use files::BlobId;
use pages::{BlockEdit, Listed, PageId, Place};
use view::methods::{ChainTx, Submit, Submitted, TxAsk, TxRef};
use view::prelude::*;

use crate::inline::Names;
use crate::sync::{Sync, Tree};

/// One page in a place's tree, in reading order: the page it is under, how deep it sits, its
/// title and whether pages sit under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) page: PageId,
    pub(crate) parent: Option<PageId>,
    pub(crate) depth: usize,
    pub(crate) title: String,
    pub(crate) has_children: bool,
}

pub(crate) async fn tree(host: Host, place: Place) -> Result<Vec<Found>, Error> {
    let listed: Vec<Listed> = host
        .query_all(|after| pages::ask::Tree {
            place: place.clone(),
            list: pages::PageRequest {
                after,
                ..pages::PageRequest::every()
            },
        })
        .await?;
    Ok(in_reading_order(listed))
}

pub(crate) fn in_reading_order(listed: Vec<Listed>) -> Vec<Found> {
    let mut under: BTreeMap<Option<PageId>, Vec<Listed>> = BTreeMap::new();
    let known: BTreeSet<PageId> = listed.iter().map(|listed| listed.page.id).collect();
    for listed in listed {
        let parent = listed.page.parent.filter(|parent| known.contains(parent));
        under.entry(parent).or_default().push(listed);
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
            parent: listed.page.parent.filter(|parent| known.contains(parent)),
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
    let authors = host
        .query_all(|after| pages::ask::Authors {
            page,
            list: pages::PageRequest {
                after,
                ..pages::PageRequest::every()
            },
        })
        .await?;
    let mut sync = Sync::of(page, row.seq, Tree::of(blocks));
    for author in authors {
        let by = sync.authors.entry(author.block).or_default();
        by.insert(author.by, author.to_seq);
    }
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
    parent: Option<PageId>,
    title: String,
) -> Result<Submitted, Error> {
    let op = pages::Op::CreatePage {
        page,
        place,
        parent,
        title,
    };
    host.ask::<Submit<pages::Pages>>(op).await
}

pub(crate) async fn move_page(
    host: Host,
    page: PageId,
    parent: Option<PageId>,
    after: Option<PageId>,
) -> Result<Submitted, Error> {
    let op = pages::Op::MovePage {
        page,
        parent,
        after,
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

async fn whole(host: &Host, path: &str, at: Option<BlobId>, size: u64) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::with_capacity(size as usize);
    while (bytes.len() as u64) < size {
        let contents = host
            .query(files::ask::Read {
                path: path.to_owned(),
                at,
                offset: bytes.len() as u64,
                len: size - bytes.len() as u64,
            })
            .await?;
        let empty = contents.bytes.is_empty();
        bytes.extend(contents.bytes);
        if contents.eof | empty {
            break;
        }
    }
    Ok(bytes)
}

pub(crate) async fn picture(host: Host, path: String) -> Result<Option<Arc<Image>>, Error> {
    let (snapshot, entry) = host
        .query(files::ask::Stat {
            path: path.clone(),
            at: None,
        })
        .await?;
    let Some(files::Node::File { size, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let bytes = whole(&host, &path, snapshot, size).await?;
    Ok(view::picture::picture_format(&bytes)
        .map(|format| Arc::new(Image::from_bytes(format, bytes))))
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
    let shown = accounts
        .iter()
        .map(|account| (account.number, account.card.name.clone()))
        .collect();
    Ok((shown, conversations::view::Names::from_accounts(accounts)))
}
