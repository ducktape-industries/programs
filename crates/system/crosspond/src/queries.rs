//! The queries: what each one reads. They build with or without `program`, so a view reading
//! crosspond's contract links them and nothing of the light client.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx, invalid, unexpected_reply, wrong_state};

use crate::rules::carriage::open_to;
use crate::rules::open_links;
use crate::state::{
    AWAITED, CARDS, CARRIAGES, CLAIMS, DOOR, EVERY_LINK, GENESIS, HALOS, HEARD, HEARING, HOLDER,
    HOME, JOINED, LINKED, LINKS, LOWS, LinkRow, OFFERED, OFFERS, OUTBOX, PEER_READS, PEOPLE,
    PERIODS, PORTS, REACHING, RECEIPTS, RECORDING, RECORDS, RELAYS, SINCE, SPOKEN, STATUSES, STUCK,
    TAKES, TO, UNCLAIMED, UNRECORDED, UNSPOKEN, UNTOLD, UNWRITTEN,
};
use crate::{
    AccountNumber, Anchor, Cards, Carriage, Crossing, Door, EveryLink, Genesis, Hears, Holder,
    Link, LinkId, Listed, MAX_PAGE, NetworkId, OpenedBy, Packet, Receipt, Relay, RoleFrom, Status,
    Tie, TrustPeriod, Unlinked, Version, Way,
};
use abi::BlobId;
use abi::open::Open;

pub type Relays = (Vec<(LinkId, Vec<Relay>)>, Option<LinkId>);
pub type Links = (Vec<LinkId>, Option<LinkId>);
pub type Offers = (Vec<Anchor>, Option<NetworkId>);
pub type Owed = (Vec<Packet>, Option<u64>);
pub type Waits = (Vec<(AccountNumber, BlobId)>, Option<AccountNumber>);
pub type Offered = (Vec<(BlobId, u64)>, Option<BlobId>);
pub type Carriages = (Vec<(u64, Carriage)>, Option<u64>);
pub type Hearings = (Vec<(String, Hears)>, Option<String>);

pub(crate) fn spoken(ctx: &QueryCtx, role: &str) -> Result<Option<Vec<Version>>, Error> {
    SPOKEN.get(ctx, &role.to_owned())
}

pub(crate) fn section_of_role(
    ctx: &QueryCtx,
    role: &str,
    name: &str,
) -> Result<Option<Vec<u8>>, Error> {
    use programs_role::{Query, Reply};
    let env = ctx.env();
    let Some(program) = env.roles.get(role).cloned() else {
        return Ok(None);
    };
    let programs = env.role(abi::role::PROGRAMS)?.clone();
    let code = match ctx.query::<Query, Reply>(&programs, &Query::Program(program))? {
        Reply::Program {
            entry: Some(entry), ..
        } => entry.code,
        Reply::Program { entry: None, .. } => return Ok(None),
        other => return Err(unexpected_reply(&programs, "Program", &other)),
    };
    ::program::section::read(ctx, code, name)
}

pub(crate) fn speaking(ctx: &QueryCtx, role: &str) -> Result<Option<Vec<Version>>, Error> {
    let Some(section) = section_of_role(ctx, role, ::program::crosspond::SECTION)? else {
        return Ok(None);
    };
    let spoken: ::program::crosspond::Spoken =
        abi::decode(&section).map_err(::program::kernel::error_from)?;
    let versions = ::program::crosspond::versions_in(spoken, role);
    Ok((!versions.is_empty()).then_some(versions))
}

pub(crate) fn every_link(ctx: &QueryCtx, role: &str) -> Result<Option<EveryLink>, Error> {
    let Some(section) = section_of_role(ctx, role, ::program::requires::SECTION)? else {
        return Ok(None);
    };
    let program = ctx.env().role(role)?.clone();
    let stated = ::program::requires::read(&section)?.every_link;
    let told = (stated.into_iter()).find_map(|open| (open.role == role).then_some(open.told));
    Ok(told.map(|told| EveryLink { program, told }))
}

pub(crate) fn fills(ctx: &QueryCtx, role: &str, open: &EveryLink) -> bool {
    ctx.env().roles.get(role) == Some(&open.program)
}

pub(crate) fn open_to_every_link(ctx: &QueryCtx) -> Result<Vec<(String, EveryLink)>, Error> {
    let kept = EVERY_LINK.all(ctx)?.into_iter();
    Ok(kept.filter(|(role, open)| fills(ctx, role, open)).collect())
}

pub(crate) fn record(
    ctx: &QueryCtx,
    role: &str,
    version: &Version,
) -> Result<Option<String>, Error> {
    if let Some(section) = section_of_role(ctx, role, ::program::crosspond::RECORDS_SECTION)? {
        let records: ::program::crosspond::Records =
            abi::decode(&section).map_err(::program::kernel::error_from)?;
        let carried = ::program::crosspond::records_in(records, role)
            .into_iter()
            .find(|record| ctx.sha256(record.as_slice()) == *version);
        if let Some(record) = carried {
            return String::from_utf8(record)
                .map(Some)
                .map_err(|_| invalid(format!("a record of {role} in its code is not UTF-8")));
        }
    }
    RECORDS.get(ctx, version)
}

pub(crate) fn hears(
    ctx: &QueryCtx,
    link: LinkId,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<Hearings, Error> {
    let limit = page(limit);
    let mut waiting = HEARING.prefix_of(&link);
    let mut unspoken = UNSPOKEN.prefix_of(&link);
    let mut heard = HEARD.prefix_of(&link);
    if let Some(after) = after {
        let key = (link, after);
        waiting = waiting.after(HEARING.key(&key));
        unspoken = unspoken.after(UNSPOKEN.key(&key));
        heard = heard.after(HEARD.key(&key));
    }
    let waiting = HEARING.scan(ctx, waiting.limit(limit + 1))?;
    let unspoken = UNSPOKEN.scan(ctx, unspoken.limit(limit + 1))?;
    let heard = HEARD.scan(ctx, heard.limit(limit + 1))?;
    let mut roles: BTreeSet<String> = waiting.into_iter().map(|(_, role)| role).collect();
    roles.extend(unspoken.into_iter().map(|(_, role)| role));
    roles.extend(heard.into_iter().map(|((_, role), _)| role));
    let mut roles: Vec<String> = roles.into_iter().collect();
    let more = roles.len() as u64 > limit;
    roles.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more.then(|| roles.last().cloned()).flatten();
    let mut hears = Vec::with_capacity(roles.len());
    for role in roles {
        let key = (link, role);
        let held = HEARD.get(ctx, &key)?;
        let height = held.as_ref().map(|held| held.height);
        let versions = held.map(|held| held.versions).unwrap_or_default();
        let recording = versions
            .iter()
            .copied()
            .filter(|version| RECORDING.has(ctx, &(link, *version)))
            .collect();
        let unrecorded = versions
            .iter()
            .copied()
            .filter(|version| UNRECORDED.has(ctx, &(link, *version)))
            .collect();
        let state = Hears {
            waiting: HEARING.has(ctx, &key),
            unspoken: UNSPOKEN.has(ctx, &key),
            height,
            versions,
            recording,
            unrecorded,
        };
        hears.push((key.1, state));
    }
    Ok((hears, next))
}

pub(crate) fn heard(
    ctx: &QueryCtx,
    link: LinkId,
    role: String,
) -> Result<Option<Vec<Version>>, Error> {
    Ok(HEARD.get(ctx, &(link, role))?.map(|heard| heard.versions))
}

pub(crate) fn offers(
    ctx: &QueryCtx,
    link: LinkId,
    port: String,
    after: Option<BlobId>,
    limit: Option<u32>,
) -> Result<Offered, Error> {
    let limit = page(limit);
    let mut range = OFFERS.prefix_of(&(link, port.clone()));
    if let Some(after) = after {
        range = range.after(OFFERS.key(&(link, port, abi::encode(&after))));
    }
    let mut rows: Vec<(BlobId, u64)> = OFFERS
        .scan(ctx, range.limit(limit + 1))?
        .into_iter()
        .map(|(_, offered)| offered)
        .collect();
    let more = rows.len() as u64 > limit;
    rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more.then(|| rows.last().map(|(blob, _)| *blob)).flatten();
    Ok((rows, next))
}

pub(crate) fn carriage(ctx: &QueryCtx, request: u64) -> Result<Option<Carriage>, Error> {
    CARRIAGES.get(ctx, &request)
}

pub(crate) fn open_carriages(
    ctx: &QueryCtx,
    after: Option<u64>,
    limit: Option<u32>,
) -> Result<Carriages, Error> {
    let limit = page(limit);
    let mut range = UNCLAIMED.prefix_of(&());
    if let Some(after) = after {
        range = range.after(UNCLAIMED.key(&after));
    }
    let requests = UNCLAIMED.scan(ctx, range.limit(limit + 1))?;
    carriages_of(ctx, requests, limit)
}

pub(crate) fn claimed(
    ctx: &QueryCtx,
    key: Vec<u8>,
    after: Option<u64>,
    limit: Option<u32>,
) -> Result<Carriages, Error> {
    let limit = page(limit);
    let mut range = CLAIMS.prefix_of(&key);
    if let Some(after) = after {
        range = range.after(CLAIMS.key(&(key, after)));
    }
    let requests = CLAIMS
        .scan(ctx, range.limit(limit + 1))?
        .into_iter()
        .map(|(_, request)| request)
        .collect();
    carriages_of(ctx, requests, limit)
}

fn carriages_of(ctx: &QueryCtx, mut requests: Vec<u64>, limit: u64) -> Result<Carriages, Error> {
    let more = requests.len() as u64 > limit;
    requests.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more.then(|| requests.last().copied()).flatten();
    let mut carriages = Vec::new();
    for request in requests {
        if let Some(carriage) = CARRIAGES.get(ctx, &request)? {
            carriages.push((request, carriage));
        }
    }
    Ok((carriages, next))
}

pub(crate) fn delegated(ctx: &QueryCtx, message: u64, port: &str) -> Result<Option<LinkId>, Error> {
    use crate::state::{Parked, REPLIES, Step};

    let id = (ctx.env().program.clone(), message);
    let Some(Parked {
        key: (link, _),
        step: Step::RunningFor { port: role },
        ..
    }) = REPLIES.get(ctx, &id)?
    else {
        return Ok(None);
    };
    Ok((role == port).then_some(link))
}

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
    let key = (to, seq);
    let people = PEOPLE.get(ctx, &key)?.map(crate::rows::cards);
    match people {
        Some(cards) => Ok(Some(cards)),
        None => CARDS.get(ctx, &key),
    }
}

pub(crate) fn waiting(
    ctx: &QueryCtx,
    link: LinkId,
    after: Option<AccountNumber>,
    limit: Option<u32>,
) -> Result<Waits, Error> {
    let limit = page(limit);
    let mut scan = AWAITED.prefix_of(&link);
    if let Some(after) = after {
        scan = scan.after(AWAITED.key(&(link, after)));
    }
    let rows = AWAITED.scan(ctx, scan.limit(limit + 1))?;
    Ok(waits(rows, limit))
}

pub(crate) type Awaited = ((LinkId, AccountNumber), Open<Crossing>);

pub(crate) fn waits(mut rows: Vec<Awaited>, limit: u64) -> Waits {
    let more = rows.len() as u64 > limit;
    rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next = more
        .then(|| rows.last().map(|((_, account), _)| *account))
        .flatten();
    let waiting = rows
        .into_iter()
        .filter_map(|((_, account), card)| Some((account, card.read()?.avatar?)))
        .collect();
    (waiting, next)
}

pub(crate) fn holder(ctx: &QueryCtx) -> Result<Holder, Error> {
    Ok(HOLDER.get(ctx)?.unwrap_or(Holder::Vote))
}

pub(crate) fn link_row(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    Ok(LINKS.get(ctx, &link)?.map(link_of))
}

pub(crate) fn link_told(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    let Some(mut row) = link_row(ctx, link)? else {
        return Ok(None);
    };
    let silent = match row.closed {
        true => None,
        false => crate::hosts::silent(ctx)?,
    };
    row.refused = refused(ctx, link, silent)?;
    Ok(Some(row))
}

fn refused(ctx: &QueryCtx, link: LinkId, silent: Option<String>) -> Result<Option<String>, Error> {
    let not_written = match silent {
        Some(silent) => Some(silent),
        None => unwritten(ctx, link)?,
    };
    let not_read = STUCK
        .get(ctx, &(link, Way::Reading as u8))?
        .map(|why| format!("a letter of it was not taken whole: {why}"));
    let refused: Vec<String> = not_written.into_iter().chain(not_read).collect();
    Ok((!refused.is_empty()).then(|| refused.join("; ")))
}

pub(crate) fn links(
    ctx: &QueryCtx,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<(Vec<Listed>, Option<LinkId>), Error> {
    let after = after.map(|link| LINKS.key(&link));
    let batch = LINKS.batch(ctx, after.as_deref(), page(limit))?;
    let next = (batch.next.as_ref())
        .and_then(|_| batch.rows.last())
        .map(|(link, _)| *link);
    let (silent, ported) = (crate::hosts::silent(ctx)?, PORTS.all(ctx)?);
    let every_link = open_to_every_link(ctx)?;
    let mut links = Vec::new();
    for (link, row) in batch.rows {
        let named = ported.iter().filter(|(_, from)| from.contains(&link));
        let joined = JOINED.get(ctx, &link)?.unwrap_or_default();
        let to_all = every_link.iter().filter(|_| !row.closed);
        let roles: BTreeSet<String> = (named.map(|(role, _)| role.clone()))
            .chain(joined)
            .chain(to_all.map(|(role, _)| role.clone()))
            .collect();
        let silent = silent.clone().filter(|_| !row.closed);
        links.push(Listed {
            link,
            network: row.network,
            refused: refused(ctx, link, silent)?,
            name: row.name,
            closed: row.closed,
            roles: roles.into_iter().collect(),
        });
    }
    Ok((links, next))
}

fn unwritten(ctx: &QueryCtx, link: LinkId) -> Result<Option<String>, Error> {
    let mut whys = BTreeSet::new();
    for halo in HALOS.get(ctx)?.unwrap_or_default() {
        let Some(why) = UNWRITTEN.get(ctx, &(link, halo.key))? else {
            return Ok(None);
        };
        whys.insert(why);
    }
    let whys: Vec<String> = whys.into_iter().collect();
    Ok((!whys.is_empty()).then(|| format!("its letters are not written: {}", whys.join("; "))))
}

pub(crate) fn trust_period(ctx: &QueryCtx, link: LinkId) -> Result<Option<TrustPeriod>, Error> {
    if LINKS.get(ctx, &link)?.is_none() {
        return Ok(None);
    }
    Ok(Some(TrustPeriod {
        period: PERIODS.get(ctx, &link)?,
        since: SINCE.get(ctx, &link)?,
    }))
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
        refused: None,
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

pub(crate) fn takes(
    ctx: &QueryCtx,
    role: &str,
    mut after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Links, Error> {
    loop {
        let from = after.map(|link| LINKS.key(&link));
        let batch = LINKS.batch(ctx, from.as_deref(), page(limit))?;
        let next = batch
            .next
            .as_ref()
            .and_then(|_| batch.rows.last().map(|(link, _)| *link));
        let mut links = Vec::new();
        for (link, _) in batch.rows.into_iter().filter(|(_, row)| !row.closed) {
            if crate::rules::carriage::open_to(ctx, link, role)? {
                links.push(link);
            }
        }
        if !links.is_empty() || next.is_none() {
            return Ok((links, next));
        }
        after = next;
    }
}

pub(crate) fn opened_by(
    ctx: &QueryCtx,
    link: LinkId,
    role: &str,
) -> Result<Option<OpenedBy>, Error> {
    match LINKS.get(ctx, &link)? {
        Some(row) if !row.closed => crate::rules::carriage::opened_by(ctx, link, role),
        _ => Ok(None),
    }
}

pub(crate) fn untold(
    ctx: &QueryCtx,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Links, Error> {
    let limit = page(limit);
    let after = after.map(|link| UNTOLD.key(&link));
    let batch = UNTOLD.batch(ctx, after.as_deref(), limit + 1)?;
    Ok(paged(
        batch.rows.into_iter().map(|(link, ())| link).collect(),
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

pub(crate) fn receipted(
    ctx: &QueryCtx,
    from: LinkId,
    after: u64,
    limit: Option<u32>,
) -> Result<(Vec<Receipt>, Option<u64>), Error> {
    let after = RECEIPTS
        .prefix_of(&from)
        .after(RECEIPTS.key(&(from, after)));
    let rows = RECEIPTS.scan(ctx, after.limit(page(limit)))?;
    let next = (rows.last())
        .filter(|_| rows.len() as u64 == page(limit))
        .map(|((_, seq), _)| *seq);
    let kept = |((_, seq), result)| Receipt { seq, result };
    Ok((rows.into_iter().map(kept).collect(), next))
}

pub(crate) fn status(ctx: &QueryCtx, to: LinkId, seq: u64) -> Result<Option<Status>, Error> {
    STATUSES.get(ctx, &(to, seq))
}

pub(crate) fn ports(ctx: &QueryCtx) -> Result<BTreeMap<String, Vec<LinkId>>, Error> {
    Ok(PORTS.all(ctx)?.into_iter().collect())
}

type Ported = (Vec<(String, Vec<LinkId>)>, Option<String>);

pub(crate) fn ported(
    ctx: &QueryCtx,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<Ported, Error> {
    let after = after.map(|role| PORTS.key(&role));
    let batch = PORTS.batch(ctx, after.as_deref(), page(limit))?;
    let next = (batch.next.as_ref())
        .and_then(|_| batch.rows.last())
        .map(|(role, _)| role.clone());
    Ok((batch.rows, next))
}

pub(crate) fn role_from(
    ctx: &QueryCtx,
    network: NetworkId,
    role: String,
) -> Result<RoleFrom, Error> {
    let mut open = None;
    for link in open_links(ctx, network)?.into_iter().rev() {
        if open_to(ctx, link, &role)? {
            open = Some(link);
            break;
        }
    }
    let decided = TAKES.has(ctx, &(network, role));
    Ok(RoleFrom { open, decided })
}

/// What the founding offered to link with, until a link to it is open.
pub(crate) fn unlinked(
    ctx: &QueryCtx,
    network: NetworkId,
) -> Result<Option<Open<Unlinked>>, Error> {
    let Some(offer) = OFFERED.get(ctx, &network)? else {
        return Ok(None);
    };
    if !open_links(ctx, network)?.is_empty() {
        return Ok(None);
    }
    let reaching = REACHING.get(ctx, &network)?;
    let unlinked = Unlinked {
        name: offer.name,
        why: reaching.and_then(|reaching| reaching.why),
    };
    Ok(Some(unlinked.into()))
}

pub(crate) fn linked_with(ctx: &QueryCtx, network: NetworkId) -> Result<Option<Tie>, Error> {
    for id in open_links(ctx, network)?.into_iter().rev() {
        if other_end_known(ctx, id)? {
            return Ok(Some(Tie { open: Some(id) }));
        }
    }
    for (_, id) in TO.scan(ctx, TO.prefix_of(&network))? {
        if other_end_known(ctx, id)? {
            return Ok(Some(Tie { open: None }));
        }
    }
    Ok(None)
}

fn other_end_known(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    Ok(link_row(ctx, link)?.is_some_and(|row| row.peer.is_some()))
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
