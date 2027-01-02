//! The queries: what each one reads. They build with or without `program`, so a view reading
//! crosspond's contract links them and nothing of the light client.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ProgramId, QueryCtx, invalid, not_found, wrong_state};

use crate::connect::answers;
use crate::hosts::{Carriers, carriers};
use crate::rules::carriage::open_to;
use crate::rules::open_links;
use crate::state::{
    ALLOWS, ASKED, AWAITED, CALLED_HERE, CARDS, CARRIAGES, CLAIMS, CONNECTING, EVERY_LINK, GENESIS,
    HALOS, HEARD, HEARING, HOLDER, HOME, KNOCKS, LINKED, LINKS, LOWS, LinkRow, OFFERED, OFFERS,
    OUTBOX, PEER_READS, PEOPLE, PERIODS, POSITION, REACHING, RECEIPTS, RECORDING, RECORDS, REFUSED,
    RELAYS, REQUESTS, SINCE, SPOKEN, STATUSES, STUCK, THEIRS, TO, UNCLAIMED, UNRECORDED, UNSPOKEN,
    UNTOLD, UNWRITTEN,
};
use crate::{
    AccountNumber, Allows, Anchor, Answer, Asked, Cards, Carriage, Connecting, Connection,
    Crossing, Door, EveryLink, Genesis, Greeting, Hears, Holder, Link, LinkId, Listed, MAX_PAGE,
    NetworkId, OpenedBy, Packet, Position, Receipt, Relay, RoleFrom, Stage, Status, Tie,
    TrustPeriod, Unlinked, Usable, Version, Way, Welcome, is_protocol_role,
};
use ::program::requires::Stated;
use abi::BlobId;
use abi::open::Open;
use crosspond_contract::lets::in_words;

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
    let Some(program) = ctx.env().roles.get(role).cloned() else {
        return Ok(None);
    };
    section_of(ctx, program, name)
}

fn section_of(ctx: &QueryCtx, program: ProgramId, name: &str) -> Result<Option<Vec<u8>>, Error> {
    use programs_role::{PageRequest, Section, ask};

    let asked = ask::Carries {
        programs: vec![program.clone()],
        sections: vec![name.to_owned()],
        page: PageRequest::first(1),
    };
    let page = match ctx.ask_role(asked) {
        // A programs role may leave out `sections`.
        Err(err) if err.code == ::program::code::UNSUPPORTED => {
            let Some(code) = ctx.code_of(&program)? else {
                return Ok(None);
            };
            return ::program::section::read(ctx, code, name);
        }
        answer => answer?,
    };
    let Some(carried) = page.items.into_iter().next() else {
        return Ok(None); // nothing runs under that name
    };
    match carried.sections.into_iter().next() {
        Some(Section::Read(bytes)) => Ok(Some(bytes)),
        Some(Section::Absent) => Ok(None),
        Some(Section::Unread(why)) => Err(not_found(why)),
        None => Err(not_found(format!("no answer for {program}'s {name}"))),
    }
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

/// What crosspond keeps of a link itself. Which computers carry one is halo's to say, and a program that asks
/// for a link may be answering halo or whatever halo asks, which can't be asked back.
pub(crate) fn link_kept(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    let Some(mut row) = link_row(ctx, link)? else {
        return Ok(None);
    };
    row.refused = refused(ctx, link, &Carriers::default())?;
    Ok(Some(row))
}

pub(crate) fn link_told(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    let Some(mut row) = link_row(ctx, link)? else {
        return Ok(None);
    };
    let carriers = match row.closed {
        true => Carriers::default(),
        false => carriers(ctx)?,
    };
    row.refused = refused(ctx, link, &carriers)?;
    Ok(Some(row))
}

/// What `carriers` says comes before what a computer told of its letters, since that one only names the power
/// it lacked.
fn refused(ctx: &QueryCtx, link: LinkId, carriers: &Carriers) -> Result<Option<String>, Error> {
    let not_written = match &carriers.silent {
        Some(silent) => Some(silent.clone()),
        None => unwritten(ctx, link)?.map(|why| carriers.stay_here.clone().unwrap_or(why)),
    };
    let not_read = match &carriers.bring_no_files {
        Some(why) if waits_for_a_file(ctx, link)? => Some(why.clone()),
        _ => STUCK
            .get(ctx, &(link, Way::Reading as u8))?
            .map(|why| format!("a letter of it was not taken whole: {why}")),
    };
    let refused: Vec<String> = not_written.into_iter().chain(not_read).collect();
    Ok((!refused.is_empty()).then(|| refused.join("; ")))
}

fn waits_for_a_file(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    let first = ASKED.scan(ctx, ASKED.prefix_of(&link).limit(1))?;
    Ok(!first.is_empty())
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
    let (now, once_closed) = (carriers(ctx)?, Carriers::default());
    let every_link = open_to_every_link(ctx)?;
    let mut links = Vec::new();
    for (link, row) in batch.rows {
        let to_all = every_link.iter().map(|(role, _)| role.clone());
        let mut roles: BTreeSet<String> = to_all.collect();
        roles.extend(allowed(ctx, &row.network)?.open().map(str::to_owned));
        if row.closed {
            roles.clear();
        }
        let carriers = if row.closed { &once_closed } else { &now };
        links.push(Listed {
            link,
            network: row.network,
            refused: refused(ctx, link, carriers)?,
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
    crate::rules::allowing::opened_by(ctx, link, role)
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

fn allowed(ctx: &QueryCtx, network: &NetworkId) -> Result<Allows, Error> {
    Ok(ALLOWS.get(ctx, network)?.unwrap_or_default())
}

/// The open links of each network named for a role, by that role.
pub(crate) fn ports(ctx: &QueryCtx) -> Result<BTreeMap<String, Vec<LinkId>>, Error> {
    let mut ports: BTreeMap<String, Vec<LinkId>> = BTreeMap::new();
    for (network, list) in ALLOWS.all(ctx)? {
        let links = open_links(ctx, network)?;
        for role in list.said(Answer::Named).filter(|_| !links.is_empty()) {
            let from = ports.entry(role.to_owned()).or_default();
            from.extend(&links);
            from.sort_unstable();
        }
    }
    Ok(ports)
}

type Ported = (Vec<(String, Vec<LinkId>)>, Option<String>);

pub(crate) fn ported(
    ctx: &QueryCtx,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<Ported, Error> {
    let past = |role: &String| after.as_ref().is_none_or(|after| role > after);
    let mut ports = (ports(ctx)?.into_iter()).filter(|(role, _)| past(role));
    let limit = usize::try_from(page(limit)).unwrap_or(usize::MAX);
    let page: Vec<_> = ports.by_ref().take(limit).collect();
    let next = (ports.next()).and_then(|_| page.last().map(|(role, _)| role.clone()));
    Ok((page, next))
}

pub(crate) fn role_from(
    ctx: &QueryCtx,
    network: NetworkId,
    role: String,
) -> Result<RoleFrom, Error> {
    let mut open = None;
    for link in open_links(ctx, network)?.into_iter().rev() {
        if other_end_known(ctx, link)? && open_to(ctx, link, &role)? {
            open = Some(link);
            break;
        }
    }
    let decided = allowed(ctx, &network)?.answer(&role) == Some(Answer::Named);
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

pub(crate) fn position(ctx: &QueryCtx) -> Result<Position, Error> {
    Ok(POSITION.get(ctx)?.unwrap_or(Position::Shut))
}

/// The door as an earlier build reads it: shut wherever a network is not let in by itself.
pub(crate) fn door(ctx: &QueryCtx) -> Result<Option<Door>, Error> {
    let Position::Open { roles, greeting } = position(ctx)? else {
        return Ok(None);
    };
    let nobody_yet = abi::encode(&LinkId::default()).len();
    let welcome = greeting.map(|Greeting { role, mut op }| {
        op.truncate(op.len().saturating_sub(nobody_yet));
        Welcome { role, op }
    });
    Ok(Some(Door { roles, welcome }))
}

/// The newest open link to a network whose other end is known.
pub(crate) fn newest_confirmed(
    ctx: &QueryCtx,
    network: NetworkId,
) -> Result<Option<LinkId>, Error> {
    for id in open_links(ctx, network)?.into_iter().rev() {
        if other_end_known(ctx, id)? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

pub(crate) fn name_of_network(ctx: &QueryCtx, network: &NetworkId) -> Result<String, Error> {
    let newest = TO.scan(ctx, TO.prefix_of(network).reverse().limit(1))?;
    if let Some((_, id)) = newest.first()
        && let Some(row) = LINKS.get(ctx, id)?
    {
        return Ok(row.name);
    }
    if let Some(knock) = KNOCKS.get(ctx, network)? {
        return Ok(knock.row.name);
    }
    let named = CONNECTING
        .get(ctx, network)?
        .map(|connecting| connecting.name);
    Ok(named.or(REFUSED.get(ctx, network)?).unwrap_or_default())
}

/// What a link to a network's page, to what is on its way over one link or to a switch is called.
pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let [kind, id] = path else {
        return crate::switch::label(ctx, path);
    };
    let (says, name) = match kind.as_str() {
        "network" => match abi::unhex(id).and_then(|id| id.try_into().ok()) {
            Some(network) => ("The workspace", name_of_network(ctx, &network)?),
            None => return Ok(None),
        },
        "link" => {
            let row = id.parse().ok().map(|id| LINKS.get(ctx, &id)).transpose()?;
            let name = row.flatten().map(|row| row.name);
            ("The connection with", name.unwrap_or_default())
        }
        _ => return Ok(None),
    };
    let name = crate::rules::holders::quoted(&name);
    Ok(Some(format!("{says} {name}")).filter(|_| !name.is_empty()))
}

type Connections = (Vec<Connection>, Option<NetworkId>);

/// Every network with a list of what it may use here. One that only waits for an answer has none yet, and
/// stands in `asking`.
pub(crate) fn connections(
    ctx: &QueryCtx,
    after: Option<NetworkId>,
    limit: Option<u32>,
) -> Result<Connections, Error> {
    let after = after.map(|network| ALLOWS.key(&network));
    let batch = ALLOWS.batch(ctx, after.as_deref(), page(limit))?;
    let networks = batch.rows.iter().map(|(network, _)| *network).collect();
    connections_of(ctx, networks, batch.next.is_some())
}

pub(crate) fn asking(
    ctx: &QueryCtx,
    after: Option<NetworkId>,
    limit: Option<u32>,
) -> Result<Connections, Error> {
    let after = after.map(|network| REQUESTS.key(&network));
    let batch = REQUESTS.batch(ctx, after.as_deref(), page(limit))?;
    let networks = batch.rows.iter().map(|(network, _)| *network).collect();
    connections_of(ctx, networks, batch.next.is_some())
}

fn connections_of(
    ctx: &QueryCtx,
    networks: Vec<NetworkId>,
    more: bool,
) -> Result<Connections, Error> {
    let next = networks.last().copied().filter(|_| more);
    let mut connections = Vec::new();
    for network in networks {
        connections.extend(connection(ctx, network)?);
    }
    Ok((connections, next))
}

pub(crate) fn connection(ctx: &QueryCtx, network: NetworkId) -> Result<Option<Connection>, Error> {
    let ours = ALLOWS.get(ctx, &network)?;
    let connecting = CONNECTING.get(ctx, &network)?;
    let request = REQUESTS.get(ctx, &network)?;
    if ours.is_none() & connecting.is_none() & request.is_none() {
        return Ok(None);
    }
    let link = newest_confirmed(ctx, network)?;
    let why = KNOCKS.get(ctx, &network)?.map(|knock| knock.asks.why);
    let asks = request.map(|request| Asked {
        asked: request.asked,
        roles: request.roles,
        why,
        since: request.since,
        approval: request.card.map(|card| card.number.get()),
    });
    let half = match &connecting {
        Some(Connecting {
            stage: Stage::Asking { link },
            ..
        }) => Some(*link),
        _ => None,
    };
    let stuck = match (link, half) {
        (Some(link), _) => refused(ctx, link, &carriers(ctx)?)?,
        (None, Some(half)) => unasked(ctx, half)?,
        (None, None) => None,
    };
    Ok(Some(Connection {
        network,
        name: name_of_network(ctx, &network)?,
        called: CALLED_HERE.get(ctx, &network)?,
        link,
        ours: ours.unwrap_or_default(),
        theirs: THEIRS.get(ctx, &network)?.map(|(_, theirs)| theirs),
        asks,
        connecting,
        stuck,
    }))
}

/// Why the people of the network this link waits for have not been asked, none once they have.
fn unasked(ctx: &QueryCtx, link: LinkId) -> Result<Option<String>, Error> {
    let whys = UNWRITTEN.scan(ctx, UNWRITTEN.prefix_of(&link))?;
    let whys: BTreeSet<String> = whys.into_iter().map(|(_, why)| why).collect();
    if whys.is_empty() || whys.contains(answers::IS_ASKED) {
        return Ok(None);
    }
    if whys.contains(answers::IS_SHUT) {
        return Ok(Some(answers::IS_SHUT.to_owned()));
    }
    let whys: Vec<String> = whys.into_iter().collect();
    Ok(Some(whys.join("; ")))
}

type KeptOut = (Vec<(NetworkId, String)>, Option<NetworkId>);

pub(crate) fn kept_out(
    ctx: &QueryCtx,
    after: Option<NetworkId>,
    limit: Option<u32>,
) -> Result<KeptOut, Error> {
    let after = after.map(|network| REFUSED.key(&network));
    let batch = REFUSED.batch(ctx, after.as_deref(), page(limit))?;
    let next = (batch.next.as_ref()).and_then(|_| batch.rows.last().map(|(network, _)| *network));
    Ok((batch.rows, next))
}

/// A role this network fills, as whoever lets another network use it reads of it. A protocol role we have
/// no words for goes by its own name; any other is none a network is asked about.
pub(crate) fn usable_role(ctx: &QueryCtx, role: &str) -> Result<Option<Usable>, Error> {
    let Some(program) = ctx.env().roles.get(role).cloned() else {
        return Ok(None);
    };
    Ok(usable_of(role, &stated(ctx, program)?))
}

fn stated(ctx: &QueryCtx, program: ProgramId) -> Result<Stated, Error> {
    match section_of(ctx, program, ::program::requires::SECTION)? {
        Some(section) => ::program::requires::read(&section),
        None => Ok(Stated::default()),
    }
}

fn usable_of(role: &str, stated: &Stated) -> Option<Usable> {
    let words = in_words(role);
    if words.is_none() && !is_protocol_role(role) {
        return None;
    }
    Some(Usable {
        role: role.to_owned(),
        title: words.map_or(role, |words| words.title).to_owned(),
        says: words.map_or("", |words| words.says).to_owned(),
        one_sided: words.is_some_and(|words| words.one_sided),
        from_all: stated.every_link.iter().any(|open| open.role == role),
    })
}

pub(crate) fn usable(ctx: &QueryCtx) -> Result<Vec<Usable>, Error> {
    let env = ctx.env();
    let mut filled: BTreeMap<&ProgramId, Vec<&str>> = BTreeMap::new();
    for (role, program) in env.roles.iter() {
        filled.entry(program).or_default().push(role);
    }
    let mut usable = Vec::new();
    for (program, roles) in filled {
        let stated = stated(ctx, program.clone())?;
        usable.extend(
            roles
                .into_iter()
                .filter_map(|role| usable_of(role, &stated)),
        );
    }
    usable.sort_by(|one: &Usable, other| one.role.cmp(&other.role));
    Ok(usable)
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
