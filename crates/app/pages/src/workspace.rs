//! What pages tells the program filling the hierarchy role, which alone keeps where a page sits: a
//! page made is registered, filed under its parent for its maker in the same act, a removed page is
//! ended, one brought back is said to be back and nothing of where it goes, and the pages made
//! before are registered a run at a time, each under the parent an earlier build kept for it here:
//! in that build's tree, in its order, or in the page's row alone. What was told is let go in the
//! same run, so a page taken out since is never put back.
use ::program::{AccountNumber, Error, ExecCtx};
use hierarchy_trait::Made;
use store::PageRequest;

use crate::rules::{let_parent_go, removed};
use crate::state::{PAGES, Place, SPOT, TREE};
use crate::{Page, PageId};

fn address(ctx: &ExecCtx, page: PageId) -> Option<String> {
    let number = page.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()])
}

pub(crate) fn register(ctx: &ExecCtx, pages: &[(PageId, Option<PageId>)]) {
    let pages = (pages.iter())
        .filter_map(|(page, parent)| {
            Some(Made {
                address: address(ctx, *page)?,
                members: Vec::new(),
                under: parent.and_then(|parent| address(ctx, parent)),
                by: None,
            })
        })
        .collect();
    hierarchy_trait::made(ctx, pages);
}

pub(crate) fn register_made(
    ctx: &ExecCtx,
    page: PageId,
    by: AccountNumber,
    parent: Option<PageId>,
) {
    let made = address(ctx, page).map(|address| Made {
        address,
        members: Vec::new(),
        under: parent.and_then(|parent| self::address(ctx, parent)),
        by: Some(by),
    });
    hierarchy_trait::made(ctx, made.into_iter().collect());
}

pub(crate) fn end(ctx: &ExecCtx, page: PageId) {
    hierarchy_trait::ended(ctx, address(ctx, page).into_iter().collect());
}

pub(crate) fn bring_back(ctx: &ExecCtx, page: PageId) {
    if let Some(address) = address(ctx, page) {
        hierarchy_trait::brought_back(ctx, address);
    }
}

const REGISTRATIONS_A_RUN: usize = 50;

pub(crate) fn register_existing_page(
    ctx: &ExecCtx,
    list: PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let mut pages_left = list.limit.unwrap_or(20);
    let mut after = list.after;
    let mut found = Vec::new();
    let told = hierarchy_trait::seated(ctx).is_some();
    loop {
        let one = PageRequest {
            after,
            limit: Some(1),
        };
        let walked = PAGES.range(ctx, &one)?;
        for (page, row) in &walked.items {
            let under_it = TREE.scan(ctx, TREE.prefix_of(&(row.place.key(), Some(*page))))?;
            if !removed(ctx, row)? {
                found.push((*page, parent_its_row_alone_kept(ctx, row)?));
                for (_, below) in &under_it {
                    if stands(ctx, *below)? {
                        found.push((*below, Some(*page)));
                    }
                }
            }
            if told {
                let_go(ctx, row, &under_it)?;
            }
        }
        after = walked.next;
        pages_left = pages_left.saturating_sub(1);
        let run_is_full = pages_left == 0 || found.len() >= REGISTRATIONS_A_RUN;
        if after.is_none() || run_is_full {
            break;
        }
    }
    register(ctx, &found);
    Ok(after)
}

fn stands(ctx: &ExecCtx, page: PageId) -> Result<bool, Error> {
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(false);
    };
    Ok(!removed(ctx, &row)?)
}

type InTheTree = ((Place, Option<PageId>, Vec<u8>), PageId);

fn let_go(ctx: &ExecCtx, row: &Page, under_it: &[InTheTree]) -> Result<(), Error> {
    for (kept, _) in under_it {
        TREE.remove(ctx, kept);
    }
    if let Some(position) = SPOT.get(ctx, &row.id)? {
        TREE.remove(ctx, &(row.place.key(), None, position));
        SPOT.remove(ctx, &row.id);
    }
    let_parent_go(ctx, row)
}

fn parent_its_row_alone_kept(ctx: &ExecCtx, row: &Page) -> Result<Option<PageId>, Error> {
    let Some(parent) = row.parent.filter(|_| !SPOT.has(ctx, &row.id)) else {
        return Ok(None);
    };
    Ok(stands(ctx, parent)?.then_some(parent))
}
