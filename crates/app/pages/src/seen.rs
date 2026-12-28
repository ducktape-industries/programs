//! Each account's read cursor on a page, the page seq it has read through: moved only forward by
//! its own account, and read back as the pages of a place with edits past it.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, corrupt, invalid};
use store::{PageRequest, PageResponse};

use crate::state::{BLOCKS, PAGES, PLACED, SEEN};
use crate::{PageId, Place, TITLE, Unread};

pub(crate) fn seen(ctx: &ExecCtx, page: PageId, seq: u64) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let row = PAGES
        .get(ctx, &page)?
        .ok_or_else(|| crate::rules::no_page(page))?;
    if seq > row.seq {
        return Err(invalid(format!(
            "page {page} is at seq {}, not yet {seq}: name the seq that page answered as you read it",
            row.seq
        )));
    }
    let cursor = SEEN.get(ctx, &(sender, page))?.unwrap_or(0);
    if seq > cursor {
        SEEN.put(ctx, &(sender, page), &seq);
    }
    Ok(())
}

pub(crate) fn cursor(ctx: &QueryCtx, account: AccountNumber, page: PageId) -> Result<u64, Error> {
    Ok(SEEN.get(ctx, &(account, page))?.unwrap_or(0))
}

fn unread(ctx: &QueryCtx, account: AccountNumber, id: PageId) -> Result<Option<Unread>, Error> {
    let page = PAGES
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(PLACED.prefix(), &id.to_be_bytes(), "a page with no row"))?;
    let seen = SEEN.get(ctx, &(account, id))?.unwrap_or(0);
    if page.seq <= seen {
        return Ok(None);
    }
    let Some(page) = crate::rules::standing(ctx, page)? else {
        return Ok(None);
    };
    let title = BLOCKS
        .get(ctx, &(id, TITLE))?
        .map(|title| title.text)
        .unwrap_or_default();
    Ok(Some(Unread { page, title, seen }))
}

pub(crate) fn behind(
    ctx: &QueryCtx,
    account: AccountNumber,
    place: &Place,
    list: &PageRequest,
) -> Result<PageResponse<Unread>, Error> {
    let head = PLACED.key(&place.key());
    let listing = list.listing(ctx, PageRequest::scope_of(&(account, head.clone())))?;
    let rows = PLACED
        .scan(ctx, listing.scan_ahead(&head))?
        .into_iter()
        .map(|key| Ok((PLACED.key(&key), unread(ctx, account, key.1)?)))
        .collect::<Result<Vec<_>, Error>>()?;
    let answered = listing.reply(rows);
    Ok(PageResponse {
        height: answered.height,
        items: answered.items.into_iter().flatten().collect(),
        next: answered.next,
    })
}
