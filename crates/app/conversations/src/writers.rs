//! Who wrote at each place, its threads counted: a row for every message that stands, kept as the
//! message is, so a reader meets each writer once however much was written.
use ::program::{Error, ExecCtx, QueryCtx};
use store::{Indexed, PageRequest, PageResponse, Set};

use crate::state::{MESSAGES, RootKey, Seq};
use crate::{MsgRow, Principal, Writer};

pub const WROTE: Set<(RootKey, Principal, Seq)> = Set::new("wrote/");
pub const NOTED: Indexed = Indexed::new("wrote-noted");

pub(crate) fn rewrite(ctx: &ExecCtx, row: &MsgRow) {
    let wrote = (row.root_key.clone(), row.author.clone(), row.seq);
    let stands = !row.deleted;
    if WROTE.has(ctx, &wrote) != stands {
        crate::state::toggle(ctx, &WROTE, &wrote, stands);
    }
}

pub(crate) fn at(
    ctx: &QueryCtx,
    root_key: &str,
    page: &PageRequest,
) -> Result<PageResponse<Writer>, Error> {
    match NOTED.whole(ctx)? {
        true => noted(ctx, root_key, page),
        false => read(ctx, root_key, page),
    }
}

fn noted(
    ctx: &QueryCtx,
    root_key: &str,
    page: &PageRequest,
) -> Result<PageResponse<Writer>, Error> {
    let at = root_key.to_owned();
    let listing = page.listing(ctx, WROTE.key(&at))?;
    let mut range = listing.scan(&WROTE.key(&at)).limit(1);
    let mut writers = Vec::new();
    while writers.len() as u64 <= listing.limit() {
        let Some((_, who, first)) = WROTE.scan(ctx, range.clone())?.into_iter().next() else {
            break;
        };
        let past_this_writer = WROTE.key(&(at.clone(), who.clone(), Seq::MAX));
        range = range.after(&past_this_writer);
        writers.push((past_this_writer, Writer { who, first }));
    }
    Ok(listing.reply(writers))
}

fn read(ctx: &QueryCtx, root_key: &str, page: &PageRequest) -> Result<PageResponse<Writer>, Error> {
    let at = root_key.to_owned();
    let mut writers = std::collections::BTreeMap::new();
    for ((_, seq), row) in MESSAGES.scan(ctx, MESSAGES.prefix_of(&at))? {
        if !row.deleted {
            let last = WROTE.key(&(at.clone(), row.author.clone(), Seq::MAX));
            let who = row.author;
            writers.entry(last).or_insert(Writer { who, first: seq });
        }
    }
    Ok(page.listing(ctx, WROTE.key(&at))?.reply(writers))
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &MESSAGES, limit, |_, kept| {
        rewrite(ctx, &kept.row());
        Ok(())
    })
}
