//! What pages tells the program filling the hierarchy role, which alone keeps where a page sits: a
//! page made is registered, filed under its parent for its maker in the same act, a removed page is
//! ended, one brought back is said to be back and nothing of where it goes, and the pages made
//! before are registered a run at a time, each under the parent an earlier build kept for it here:
//! in that build's tree, in its order, or in the page's row alone. What was told is let go in the
//! same run, so a page taken out since is never put back.
use ::program::{AccountNumber, Error, ExecCtx};
use hierarchy_contract::{Op, Parent, Registration};
use store::PageRequest;

use crate::rules::{let_parent_go, removed};
use crate::state::{PAGES, Place, SPOT, TREE};
use crate::{Page, PageId};

fn address(ctx: &ExecCtx, page: PageId) -> Option<String> {
    let number = page.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()])
}

pub(crate) fn register(ctx: &ExecCtx, pages: &[(PageId, Option<PageId>)]) {
    let above = |parent: Option<PageId>| Some(Parent::Entry(address(ctx, parent?)?));
    let resources: Vec<Registration> = (pages.iter())
        .filter_map(|(page, parent)| {
            Some(Registration {
                address: address(ctx, *page)?,
                members: Vec::new(),
                under: above(*parent),
            })
        })
        .collect();
    if resources.is_empty() {
        return;
    }
    hierarchy_contract::tell_the_workspace(ctx, &Op::Register { resources });
}

pub(crate) fn register_made(
    ctx: &ExecCtx,
    page: PageId,
    by: AccountNumber,
    parent: Option<PageId>,
) {
    let above = parent.and_then(|parent| address(ctx, parent));
    let (Some(address), Some(above)) = (address(ctx, page), above) else {
        return register(ctx, &[(page, None)]);
    };
    let made = Op::RegisterMade {
        address,
        by,
        parent: Parent::Entry(above),
    };
    hierarchy_contract::tell_the_workspace(ctx, &made);
}

pub(crate) fn end(ctx: &ExecCtx, page: PageId) {
    let addresses: Vec<String> = address(ctx, page).into_iter().collect();
    hierarchy_contract::tell_the_workspace(ctx, &Op::End { addresses });
}

pub(crate) fn bring_back(ctx: &ExecCtx, page: PageId) {
    if let Some(address) = address(ctx, page) {
        hierarchy_contract::tell_the_workspace(ctx, &Op::BringBack { address });
    }
}

pub(crate) fn registers_all(ctx: &ExecCtx) {
    hierarchy_contract::tell_the_workspace(ctx, &Op::RegistersAll);
}

const REGISTRATIONS_A_RUN: usize = 50;

pub(crate) fn register_existing_page(
    ctx: &ExecCtx,
    list: PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let mut pages_left = list.limit.unwrap_or(20);
    let mut after = list.after;
    let mut found = Vec::new();
    let told = ctx.env().role(hierarchy_contract::ROLE).is_ok();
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
    if after.is_none() {
        registers_all(ctx);
    }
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
