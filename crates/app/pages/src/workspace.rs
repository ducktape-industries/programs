//! What pages tells the program filling the hierarchy role, which alone keeps where a page sits: a
//! page made is registered, filed under its parent for its maker in the same act, a removed page is
//! ended, and the pages made before are registered a page at a time.
use ::program::{AccountNumber, Error, ExecCtx};
use hierarchy_contract::{Op, Parent, Registration};
use store::PageRequest;

use crate::PageId;
use crate::rules::removed;
use crate::state::PAGES;

fn address(ctx: &ExecCtx, page: PageId) -> Option<String> {
    let number = page.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()])
}

pub(crate) fn register(ctx: &ExecCtx, pages: &[PageId]) {
    let resources: Vec<Registration> = (pages.iter())
        .filter_map(|page| address(ctx, *page))
        .map(|address| Registration {
            address,
            members: Vec::new(),
            under: None,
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
        return register(ctx, &[page]);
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

pub(crate) fn registers_all(ctx: &ExecCtx) {
    hierarchy_contract::tell_the_workspace(ctx, &Op::RegistersAll);
}

pub(crate) fn register_existing_page(
    ctx: &ExecCtx,
    list: PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = PAGES.range(ctx, &list)?;
    let mut live = Vec::new();
    for (page, row) in &walked.items {
        if !removed(ctx, row)? {
            live.push(*page);
        }
    }
    register(ctx, &live);
    if walked.next.is_none() {
        registers_all(ctx);
    }
    Ok(walked.next)
}

pub(crate) fn register_existing(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let answered = register_existing_page(ctx, list)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}
