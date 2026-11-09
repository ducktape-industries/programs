//! What crosspond's placed relay reads of crosspond: the rows a member proves, read as the queries
//! of the same names read them on chain.
use ::program::{Error, QueryCtx, wrong_state};

use crate::queries::{Relays, link_of};
use crate::state::{HOME, LINKS, LOWS, OUTBOX, RECEIPTS, RELAYS};
use crate::{Link, MAX_RELAYS_PAGE, NetworkId, Packet, Receipt, Relay};

pub fn home(ctx: &QueryCtx, program: &str) -> Result<NetworkId, Error> {
    HOME.row_of(ctx, program)?
        .ok_or_else(|| wrong_state("crosspond holds no network id: its init did not run"))
}

pub fn link(ctx: &QueryCtx, program: &str, network: &NetworkId) -> Result<Option<Link>, Error> {
    Ok(LINKS.row_of(ctx, program, network)?.map(link_of))
}

pub fn outbound(ctx: &QueryCtx, program: &str, to: &NetworkId) -> Result<Vec<Packet>, Error> {
    let after = OUTBOX.prefix_of(to).after(OUTBOX.key(&(*to, 0u64)));
    Ok(OUTBOX
        .rows_of(ctx, program, after)?
        .into_iter()
        .map(|(_, packet)| packet)
        .collect())
}

pub fn receipts(ctx: &QueryCtx, program: &str, from: &NetworkId) -> Result<Vec<Receipt>, Error> {
    let after = RECEIPTS.prefix_of(from).after(RECEIPTS.key(&(*from, 0u64)));
    Ok(RECEIPTS
        .rows_of(ctx, program, after)?
        .into_iter()
        .map(|((_, seq), result)| Receipt { seq, result })
        .collect())
}

pub fn relays(ctx: &QueryCtx, program: &str, after: Option<NetworkId>) -> Result<Relays, Error> {
    let limit = usize::try_from(MAX_RELAYS_PAGE).unwrap_or(usize::MAX);
    let mut range = RELAYS.prefix_of(&());
    if let Some(after) = after {
        range = range.after(RELAYS.key(&after));
    }
    let mut rows = RELAYS.rows_of(ctx, program, range.limit(u64::from(MAX_RELAYS_PAGE) + 1))?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = more
        .then(|| rows.last().map(|(network, _)| *network))
        .flatten();
    Ok((rows, next))
}

pub fn relays_of(ctx: &QueryCtx, program: &str, link: &NetworkId) -> Result<Vec<Relay>, Error> {
    Ok(RELAYS.row_of(ctx, program, link)?.unwrap_or_default())
}

pub fn low(ctx: &QueryCtx, program: &str, to: &NetworkId) -> Result<Option<u64>, Error> {
    let newest = LOWS.rows_of(ctx, program, LOWS.prefix_of(to).reverse().limit(1))?;
    Ok(newest.first().map(|(_, n)| *n))
}
