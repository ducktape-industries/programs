//! What pages tells the program filling the hierarchy role: each page made is registered for
//! everyone, a removed page is ended, and the pages made before are registered a page at a time.
use ::program::{Error, ExecCtx};
use hierarchy::{Op, Registration};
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
    hierarchy::tell_the_workspace(ctx, &Op::Register { resources });
}

pub(crate) fn end(ctx: &ExecCtx, page: PageId) {
    let addresses: Vec<String> = address(ctx, page).into_iter().collect();
    hierarchy::tell_the_workspace(ctx, &Op::End { addresses });
}

pub(crate) fn register_existing(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let walked = PAGES.range(ctx, &list)?;
    let mut live = Vec::new();
    for (page, row) in &walked.items {
        if !removed(ctx, row)? {
            live.push(*page);
        }
    }
    register(ctx, &live);
    if walked.next.is_none() {
        hierarchy::tell_the_workspace(ctx, &Op::RegistersAll);
    }
    ctx.set_return_data(abi::encode(&walked.next));
    Ok(())
}
