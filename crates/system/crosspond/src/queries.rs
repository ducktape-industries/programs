//! The queries: what each one reads. They build with or without `program`, so a view reading
//! crosspond's contract links them and nothing of the light client.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, wrong_state};

use crate::state::{
    CARDS, DOOR, GENESIS, HALOS, HOLDER, HOME, LINKED, LINKS, LOWS, LinkRow, OFFERED, OUTBOX,
    PEER_READS, PORTS, RECEIPTS, RELAYS, STATUSES, TO, WAITING,
};
use crate::{
    AccountNumber, Anchor, Cards, Door, Genesis, Holder, HomeCard, Link, LinkId, MAX_PAGE,
    NetworkId, Packet, Receipt, Relay, Status,
};
use abi::BlobId;

pub type Relays = (Vec<(LinkId, Vec<Relay>)>, Option<LinkId>);
pub type Links = (Vec<LinkId>, Option<LinkId>);
pub type Offers = (Vec<Anchor>, Option<NetworkId>);
pub type Owed = (Vec<Packet>, Option<u64>);
pub type Waits = (Vec<(AccountNumber, BlobId)>, Option<AccountNumber>);

pub(crate) fn home(ctx: &QueryCtx) -> Result<NetworkId, Error> {
    HOME.get(ctx)?
        .ok_or_else(|| wrong_state("crosspond holds no network id: its init did not run"))
}

pub(crate) fn genesis(ctx: &QueryCtx) -> Result<Option<Genesis>, Error> {
    GENESIS.get(ctx)
}

pub(crate) fn peer_reads(ctx: &QueryCtx, link: LinkId) -> Result<Option<u8>, Error> {
    PEER_READS.get(ctx, &link)
}

pub(crate) fn cards(ctx: &QueryCtx, to: LinkId, seq: u64) -> Result<Option<Cards>, Error> {
    CARDS.get(ctx, &(to, seq))
}

pub(crate) fn waiting(
    ctx: &QueryCtx,
    link: LinkId,
    after: Option<AccountNumber>,
    limit: Option<u32>,
) -> Result<Waits, Error> {
    let limit = page(limit);
    let mut scan = WAITING.prefix_of(&link);
    if let Some(after) = after {
        scan = scan.after(WAITING.key(&(link, after)));
    }
    let rows = WAITING.scan(ctx, scan.limit(limit + 1))?;
    Ok(waits(rows, limit))
}

pub(crate) fn waits(mut rows: Vec<((LinkId, AccountNumber), HomeCard)>, limit: u64) -> Waits {
    let more = rows.len() as u64 > limit;
    rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more
        .then(|| rows.last().map(|((_, account), _)| *account))
        .flatten();
    let waiting = rows
        .into_iter()
        .filter_map(|((_, account), card)| card.avatar.map(|avatar| (account, avatar)))
        .collect();
    (waiting, next)
}

pub(crate) fn holder(ctx: &QueryCtx) -> Result<Holder, Error> {
    Ok(HOLDER.get(ctx)?.unwrap_or(Holder::Vote))
}

pub(crate) fn link_row(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    Ok(LINKS.get(ctx, &link)?.map(link_of))
}

pub(crate) fn link_of(row: LinkRow) -> Link {
    Link {
        network: row.network,
        peer: row.peer,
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

pub(crate) fn page(limit: Option<u32>) -> u64 {
    u64::from(limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE))
}

fn paged(mut links: Vec<LinkId>, limit: u64) -> Links {
    let more = links.len() as u64 > limit;
    links.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more.then(|| links.last().copied()).flatten();
    (links, next)
}

pub(crate) fn linked(
    ctx: &QueryCtx,
    name: &str,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Links, Error> {
    let name = name.to_owned();
    let limit = page(limit);
    let mut range = LINKED.prefix_of(&name);
    if let Some(after) = after {
        range = range.after(LINKED.key(&(name, after)));
    }
    let rows = LINKED.scan(ctx, range.limit(limit + 1))?;
    Ok(paged(
        rows.into_iter().map(|(_, link)| link).collect(),
        limit,
    ))
}

pub(crate) fn to(
    ctx: &QueryCtx,
    network: NetworkId,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Links, Error> {
    let limit = page(limit);
    let mut range = TO.prefix_of(&network);
    if let Some(after) = after {
        range = range.after(TO.key(&(network, after)));
    }
    let rows = TO.scan(ctx, range.limit(limit + 1))?;
    Ok(paged(
        rows.into_iter().map(|(_, link)| link).collect(),
        limit,
    ))
}

pub(crate) fn owed_page(mut packets: Vec<Packet>, limit: u64) -> Owed {
    let more = packets.len() as u64 > limit;
    packets.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more
        .then(|| packets.last().map(|packet| packet.seq))
        .flatten();
    (packets, next)
}

pub(crate) fn outbound(
    ctx: &QueryCtx,
    to: LinkId,
    after: u64,
    limit: Option<u32>,
) -> Result<Owed, Error> {
    let limit = page(limit);
    let range = OUTBOX.prefix_of(&to).after(OUTBOX.key(&(to, after)));
    let rows = OUTBOX.scan(ctx, range.limit(limit + 1))?;
    Ok(owed_page(
        rows.into_iter().map(|(_, packet)| packet).collect(),
        limit,
    ))
}

pub(crate) fn receipts(ctx: &QueryCtx, from: LinkId, after: u64) -> Result<Vec<Receipt>, Error> {
    let after = RECEIPTS
        .prefix_of(&from)
        .after(RECEIPTS.key(&(from, after)));
    Ok(RECEIPTS
        .scan(ctx, after)?
        .into_iter()
        .map(|((_, seq), result)| Receipt { seq, result })
        .collect())
}

pub(crate) fn status(ctx: &QueryCtx, to: LinkId, seq: u64) -> Result<Option<Status>, Error> {
    STATUSES.get(ctx, &(to, seq))
}

pub(crate) fn ports(ctx: &QueryCtx) -> Result<BTreeMap<String, Vec<LinkId>>, Error> {
    Ok(PORTS.all(ctx)?.into_iter().collect())
}

pub(crate) fn relays(
    ctx: &QueryCtx,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Relays, Error> {
    let limit = limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE);
    let after = after.map(|link| RELAYS.key(&link));
    let batch = RELAYS.batch(ctx, after.as_deref(), u64::from(limit))?;
    let next = batch
        .next
        .as_ref()
        .and_then(|_| batch.rows.last().map(|(link, _)| *link));
    Ok((batch.rows, next))
}

pub(crate) fn low(ctx: &QueryCtx, to: LinkId) -> Result<Option<u64>, Error> {
    let newest = LOWS.scan(ctx, LOWS.prefix_of(&to).reverse().limit(1))?;
    Ok(newest.first().map(|(_, n)| *n))
}

pub(crate) fn halos(ctx: &QueryCtx) -> Result<Vec<Relay>, Error> {
    Ok(HALOS.get(ctx)?.unwrap_or_default())
}

pub(crate) fn door(ctx: &QueryCtx) -> Result<Option<Door>, Error> {
    Ok(DOOR.get(ctx)?.flatten())
}

pub(crate) fn offered(
    ctx: &QueryCtx,
    after: Option<NetworkId>,
    limit: Option<u32>,
) -> Result<Offers, Error> {
    let limit = limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE);
    let after = after.map(|network| OFFERED.key(&network));
    let batch = OFFERED.batch(ctx, after.as_deref(), u64::from(limit))?;
    let next = batch
        .next
        .as_ref()
        .and_then(|_| batch.rows.last().map(|(network, _)| *network));
    let offers = batch.rows.into_iter().map(|(_, anchor)| anchor).collect();
    Ok((offers, next))
}
