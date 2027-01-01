//! What the lists call a quickchat (`called`), and where that is a label, whose title a device alone can tell.
use ::program::{Error, QueryCtx};
use identity_role::ReadingAccount as _;
use store::things::{LISTED, Thing};

use crate::rules::{mine, quickchat};
use crate::state::{NAMES, QUICKCHATS};
use crate::{PageRequest, PageResponse, QuickchatId, QuickchatRow, called};

fn named(id: QuickchatId, title: &str) -> Thing {
    Thing::named(vec![id.to_string()], title)
}

/// With no public name, or one replaced under seal, only a device can tell the title. A change of who keeps
/// keys must not make a public label into the title of an earlier encrypted talk.
fn line(ctx: &QueryCtx, row: &QuickchatRow, called: &str) -> Thing {
    let is_a_label = row.title.is_none() || NAMES.has(ctx, &row.id);
    named(row.id, called).is_a_label(is_a_label)
}

fn listed_id(path: &[String]) -> Option<QuickchatId> {
    path.first()?.parse().ok()
}

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some(id) = listed_id(path) else {
        return Ok(Some(Thing::default()));
    };
    if !QUICKCHATS.has(ctx, &id) {
        return Ok(None);
    }
    Ok(Some(match quickchat(ctx, id)? {
        Some(row) => line(ctx, &row, &called::one(ctx, &row)?),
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
    let items = things.map(|(row, title)| line(ctx, row, &title)).collect();
    Ok(PageResponse {
        height: rows.height,
        items,
        next: rows.next,
    })
}
