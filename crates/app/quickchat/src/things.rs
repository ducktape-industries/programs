//! What a list says of quickchats: the one a link leads into and those the reader is a peer of, each
//! by its title.
use ::program::{Error, QueryCtx};
use identity_contract::ReadingAccount as _;
use store::things::{LISTED, Thing};

use crate::rules::{mine, quickchat};
use crate::state::QUICKCHATS;
use crate::{PageRequest, PageResponse, QuickchatId, QuickchatRow};

fn called(row: &QuickchatRow) -> Thing {
    Thing::named(vec![row.id.to_string()], row.shown_title())
}

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some(id) = path.first().and_then(|id| id.parse::<QuickchatId>().ok()) else {
        return Ok(Some(Thing::default()));
    };
    if !QUICKCHATS.has(ctx, &id) {
        return Ok(None);
    }
    Ok(Some(match quickchat(ctx, id)? {
        Some(row) => called(&row),
        None => Thing::named(vec![id.to_string()], "").leaves_lists(),
    }))
}

pub(crate) fn listed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Thing>, Error> {
    match ctx.reading()?.account() {
        Some(account) => Ok(mine(ctx, account, page)?.map(|row| called(&row))),
        None => Ok(page
            .listing(ctx, PageRequest::scope_of(&LISTED))?
            .page(Vec::new(), None)),
    }
}
