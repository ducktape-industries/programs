//! The reads and writes of pages in the pages program: the pages in each place, a page's blocks
//! and what landed on it since, an edit's op and its frame, pictures from duckfs, and names.
use std::collections::{BTreeMap, BTreeSet};

use pages_contract::{BlockEdit, PageId, Place, Titled};
use view::bulk;
use view::methods::{BulkStep, Bulked, Submit, Submitted, encode};
use view::pictures::picture_in_chunks;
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

pub(crate) fn in_reading_order(
    titled: &[Titled],
    parent_of: impl Fn(PageId) -> Option<PageId>,
    order_of: impl Fn(PageId) -> Option<Vec<PageId>>,
) -> Vec<Found> {
    let known: BTreeSet<PageId> = titled.iter().map(|titled| titled.page).collect();
    let parent = |page: PageId| parent_of(page).filter(|parent| known.contains(parent));
    let mut under: BTreeMap<Option<PageId>, Vec<Titled>> = BTreeMap::new();
    for titled in titled {
        under
            .entry(parent(titled.page))
            .or_default()
            .push(titled.clone());
    }
    for (above, pages) in under.iter_mut() {
        let Some(order) = above.and_then(&order_of) else {
            continue;
        };
        pages.sort_by_key(|titled| {
            let at = order.iter().position(|page| *page == titled.page);
            (at.unwrap_or(order.len()), titled.page)
        });
    }
    let mut found = Vec::new();
    let mut stack: Vec<(Titled, usize)> = under
        .remove(&None)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .map(|titled| (titled, 0))
        .collect();
    while let Some((titled, depth)) = stack.pop() {
        let children = under.remove(&Some(titled.page)).unwrap_or_default();
        let has_children = !children.is_empty();
        stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
        found.push(Found {
            page: titled.page,
            parent: parent(titled.page),
            depth,
            title: titled.title,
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
    match bulk::send(&host, steps.collect()).await {
        Err(refusal) if bulk::is_not_run_here(&refusal) => in_turn(&host, makes, edit).await,
        answered => answered.map(Bulked::submitted),
    }
}

async fn in_turn(
    host: &Host,
    makes: Vec<pages_contract::Op>,
    edit: pages_contract::Op,
) -> Result<Submitted, Error> {
    for make in makes {
        match host.ask::<Submit<pages_contract::Contract>>(make).await? {
            Submitted::Applied { .. } => {}
            Submitted::Refused { refusal, .. } if is_made_already(&refusal) => {}
            stopped => return Ok(stopped),
        }
    }
    host.ask::<Submit<pages_contract::Contract>>(edit).await
}

fn is_made_already(refusal: &Error) -> bool {
    refusal.code == abi::reason::ALREADY_EXISTS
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
    let held = file_reads::whole(&host, &file).await?;
    picture_in_chunks(
        &host,
        &file_reads::blobs(&held),
        view::file_preview::Shows::default(),
    )
    .await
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
