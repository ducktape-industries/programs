//! The queries: what each one reads. They build with or without `program`, so a view reading
//! crosspond's contract links them and nothing of the light client.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, wrong_state};

use crate::state::{
    ALIASES, HOLDER, HOME, LINKED, LINKS, LOWS, LinkRow, NAMED, NAMES, OUTBOX, PORTS, RECEIPTS,
    RELAYS, STATUSES,
};
use crate::{
    AccountNumber, Foreign, Holder, Link, MAX_RELAYS_PAGE, NetworkId, Packet, Receipt, Relay,
    Status,
};

pub type Relays = (Vec<(NetworkId, Vec<Relay>)>, Option<NetworkId>);

pub(crate) fn home(ctx: &QueryCtx) -> Result<NetworkId, Error> {
    HOME.get(ctx)?
        .ok_or_else(|| wrong_state("crosspond holds no network id: its init did not run"))
}

pub(crate) fn holder(ctx: &QueryCtx) -> Result<Holder, Error> {
    Ok(HOLDER.get(ctx)?.unwrap_or(Holder::Vote))
}

pub(crate) fn link_row(ctx: &QueryCtx, network: &NetworkId) -> Result<Option<Link>, Error> {
    Ok(LINKS.get(ctx, network)?.map(link_of))
}

pub(crate) fn link_of(row: LinkRow) -> Link {
    Link {
        name: row.name,
        epoch_length: row.epoch_length,
        trusted: row.trusted.epoch,
        header: row.header.map(|header| header.height),
        next_in: row.next_in,
        next_out: row.next_out,
        refused: row.refused,
        closed: row.closed,
        validators: row.trusted.validators,
    }
}

pub(crate) fn linked(ctx: &QueryCtx, name: &str) -> Result<Vec<NetworkId>, Error> {
    Ok(LINKED
        .scan(ctx, LINKED.prefix_of(&name.to_owned()))?
        .into_iter()
        .map(|(_, network)| network)
        .collect())
}

pub(crate) fn outbound(ctx: &QueryCtx, to: &NetworkId, after: u64) -> Result<Vec<Packet>, Error> {
    let after = OUTBOX.prefix_of(to).after(OUTBOX.key(&(*to, after)));
    Ok(OUTBOX
        .scan(ctx, after)?
        .into_iter()
        .map(|(_, packet)| packet)
        .collect())
}

pub(crate) fn receipts(
    ctx: &QueryCtx,
    from: &NetworkId,
    after: u64,
) -> Result<Vec<Receipt>, Error> {
    let after = RECEIPTS
        .prefix_of(from)
        .after(RECEIPTS.key(&(*from, after)));
    Ok(RECEIPTS
        .scan(ctx, after)?
        .into_iter()
        .map(|((_, seq), result)| Receipt { seq, result })
        .collect())
}

pub(crate) fn status(ctx: &QueryCtx, to: &NetworkId, seq: u64) -> Result<Option<Status>, Error> {
    STATUSES.get(ctx, &(*to, seq))
}

pub(crate) fn ports(ctx: &QueryCtx) -> Result<BTreeMap<String, Vec<NetworkId>>, Error> {
    Ok(PORTS.all(ctx)?.into_iter().collect())
}

pub(crate) fn name(ctx: &QueryCtx, foreign: Foreign) -> Result<Option<String>, Error> {
    NAMES.get(ctx, &(foreign.network, foreign.account))
}

pub(crate) fn alias(ctx: &QueryCtx, alias: AccountNumber) -> Result<Option<Foreign>, Error> {
    ALIASES.get(ctx, &alias)
}

pub(crate) fn named(
    ctx: &QueryCtx,
    network: NetworkId,
    name: String,
) -> Result<Vec<AccountNumber>, Error> {
    Ok(NAMED
        .scan(ctx, NAMED.prefix_of(&(network, name)))?
        .into_iter()
        .map(|(_, _, account)| account)
        .collect())
}

pub(crate) fn relays(
    ctx: &QueryCtx,
    after: Option<NetworkId>,
    limit: Option<u32>,
) -> Result<Relays, Error> {
    let limit = limit.unwrap_or(MAX_RELAYS_PAGE).clamp(1, MAX_RELAYS_PAGE);
    let after = after.map(|network| RELAYS.key(&network));
    let batch = RELAYS.batch(ctx, after.as_deref(), u64::from(limit))?;
    let next = batch
        .next
        .as_ref()
        .and_then(|_| batch.rows.last().map(|(network, _)| *network));
    Ok((batch.rows, next))
}

pub(crate) fn low(ctx: &QueryCtx, to: &NetworkId) -> Result<Option<u64>, Error> {
    let newest = LOWS.scan(ctx, LOWS.prefix_of(to).reverse().limit(1))?;
    Ok(newest.first().map(|(_, n)| *n))
}
