//! What the lists call a quickchat (`called`), and when that label is not its title.
use ::program::{Error, QueryCtx};
use identity_role::ReadingAccount as _;
use store::things::{LISTED, Thing};

use crate::rules::{mine, quickchat};
use crate::state::{NAMES, QUICKCHATS};
use crate::{PageRequest, PageResponse, QuickchatId, called};

fn named(id: QuickchatId, title: &str) -> Thing {
    Thing::named(vec![id.to_string()], title)
}

fn listed_id(path: &[String]) -> Option<QuickchatId> {
    path.first()?.parse().ok()
}

/// With no public name or one replaced under seal, only a device can tell the title. A change
/// of who keeps keys must not make a public label into the title of an earlier encrypted talk.
pub(crate) fn local_title(ctx: &QueryCtx, path: &[String]) -> Result<bool, Error> {
    let Some(id) = listed_id(path) else {
        return Ok(false);
    };
    let Some(row) = quickchat(ctx, id)? else {
        return Ok(false);
    };
    Ok(row.title.is_none() || NAMES.has(ctx, &id))
}

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some(id) = listed_id(path) else {
        return Ok(Some(Thing::default()));
    };
    if !QUICKCHATS.has(ctx, &id) {
        return Ok(None);
    }
    Ok(Some(match quickchat(ctx, id)? {
        Some(row) => named(id, &called::one(ctx, &row)?),
        None => named(id, "").leaves_lists(),
    }))
}

pub(crate) fn listed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Thing>, Error> {
    let Some(account) = ctx.reading()?.account() else {
        let listing = page.listing(ctx, PageRequest::scope_of(&LISTED))?;
        return Ok(listing.page(Vec::new(), None));
    };
    let rows = mine(ctx, account, page)?;
    let titles = called::all(ctx, &rows.items)?;
    let things = rows.items.iter().zip(titles);
    let items = things.map(|(row, title)| named(row.id, &title)).collect();
    Ok(PageResponse {
        height: rows.height,
        items,
        next: rows.next,
    })
}
