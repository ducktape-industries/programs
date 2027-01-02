//! What crosspond's placed relay reads of crosspond: the rows a member proves, read as the queries
//! of the same names read them on chain, whether crosspond admits a Join over those rows, and which
//! blob offered to a link a request proven there asks for.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, invalid, not_found, stale, unauthorized, wrong_state};
use abi::BlobId;
use store::KeyCodec as _;

use crate::admit::{By, Held, Joining, Stands, admitted, pinned};
use crate::rules::carriage::offer_key;
use crate::rules::{peer_of, proven, unlapsed};
use crate::{Op, Place, Rows, light};

use crate::queries::{Owed, Waits, link_of, owed_page, page, waits};
use crate::state::{
    AGAIN, ALLOWS, ASKS, AWAITED, BEGINNING, CARRIAGES, CLAIMS, CLOSED, CLOSING, CONNECTING,
    EVERY_LINK, FORMATS, GENESIS, HALOS, HEARD, HEARING, HOME, KNOCKS, LETTERS, LINE, LINKS, LOWS,
    LinkRow, MEETING, MEETS, NAMED, NEXT_LOOK, OFFERS, OPEN_TO, OPENED, OUTBOX, PAIRED, PEER_READS,
    PERIODS, POSITION, READS, RECEIPTS, RECORDING, REFUSED, RELAYS, REPEATED, REPORTED, SETTLED_AT,
    SINCE, SPOKE, SPOKEN, STANDS, STANDS_FROM, STOOD, TAKEN, THEIRS, UNCLAIMED, UNTOLD, WRITTEN,
    WROTE, Wrote,
};
use crate::{
    AccountNumber, Allows, Asks, Beginning, Carriage, Carrying, Connecting, EveryLink, Genesis,
    Header, Link, LinkId, MAX_PAGE, NetworkId, Opened, Position, Relay, Row, Taken, Version,
};

pub fn rows_of_halos() -> Vec<Vec<u8>> {
    vec![NAMED.key(), HALOS.key(), MEETING.key()]
}

pub fn rows_of_links() -> Vec<Vec<u8>> {
    let tables = [
        RELAYS.prefix(),
        MEETS.prefix(),
        OPEN_TO.prefix(),
        UNTOLD.prefix(),
        CONNECTING.prefix(),
    ];
    let named = [NAMED.key(), HALOS.key()];
    named.into_iter().chain(tables.map(Vec::from)).collect()
}

/// The networks this one connects with, and whether this halo is one that looks for them.
pub fn rows_of_sought() -> Vec<Vec<u8>> {
    vec![NAMED.key(), HALOS.key(), CONNECTING.prefix().into()]
}

pub fn rows_of_carriages(node: &[u8]) -> Vec<Vec<u8>> {
    vec![
        HALOS.key(),
        UNCLAIMED.prefix().into(),
        CLAIMS.key(&node.to_vec()),
    ]
}

/// The tables a relay reads for a link, whose keys its number begins.
fn tables_of_links() -> [&'static str; 19] {
    [
        LINKS.prefix(),
        RELAYS.prefix(),
        OPENED.prefix(),
        LETTERS.prefix(),
        FORMATS.prefix(),
        TAKEN.prefix(),
        STOOD.prefix(),
        WRITTEN.prefix(),
        REPEATED.prefix(),
        AGAIN.prefix(),
        REPORTED.prefix(),
        STANDS_FROM.prefix(),
        SETTLED_AT.prefix(),
        PEER_READS.prefix(),
        AWAITED.prefix(),
        HEARING.prefix(),
        RECORDING.prefix(),
        CLOSED.prefix(),
        UNTOLD.prefix(),
    ]
}

/// The rows a relay reads whichever link it looks at.
fn rows_beside_links() -> [Vec<u8>; 6] {
    [
        CLAIMS.prefix().into(),
        NAMED.key(),
        HALOS.key(),
        GENESIS.key(),
        STANDS.key(),
        SPOKE.key(),
    ]
}

pub fn rows_of_link(link: LinkId) -> Vec<Vec<u8>> {
    let link = link.key_bytes();
    let of_it = tables_of_links().map(|table| [table.as_bytes(), link.as_slice()].concat());
    of_it.into_iter().chain(rows_beside_links()).collect()
}

/// All that `rows_of_link` names, of whatever link.
pub fn rows_of_any_link() -> Vec<Vec<u8>> {
    let of_all = tables_of_links().map(Vec::from);
    of_all.into_iter().chain(rows_beside_links()).collect()
}

/// Whether what is owed over a link may have changed with one of the rows of these keys.
pub fn concerns(link: LinkId, moved: &[&[u8]]) -> bool {
    let read = rows_of_link(link);
    let mut keys = moved.iter();
    keys.any(|key| read.iter().any(|row| key.starts_with(row)))
}

pub fn home(ctx: &QueryCtx, program: &str) -> Result<NetworkId, Error> {
    HOME.row_of(ctx, program)?
        .ok_or_else(|| wrong_state("crosspond holds no network id: its init did not run"))
}

pub fn genesis(ctx: &QueryCtx, program: &str) -> Result<Option<Genesis>, Error> {
    GENESIS.row_of(ctx, program)
}

pub fn beginning(ctx: &QueryCtx, program: &str) -> Result<Option<Beginning>, Error> {
    BEGINNING.row_of(ctx, program)
}

pub fn leads(ctx: &QueryCtx, name: &str, beginning: &Beginning, header: &Header) -> bool {
    !beginning.names_validators() || light::led(ctx, name, beginning, header).is_ok()
}

pub fn halos(ctx: &QueryCtx, program: &str) -> Result<Vec<Relay>, Error> {
    Ok(HALOS.row_of(ctx, program)?.unwrap_or_default())
}

pub fn named(ctx: &QueryCtx, program: &str) -> Result<Vec<Relay>, Error> {
    match NAMED.row_of(ctx, program)? {
        Some(named) => Ok(named),
        None => halos(ctx, program),
    }
}

pub fn meeting(ctx: &QueryCtx, program: &str) -> Result<Option<crate::Coordinators>, Error> {
    MEETING.row_of(ctx, program)
}

pub fn meets(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
) -> Result<Option<crate::Coordinators>, Error> {
    MEETS.row_of(ctx, program, &link)
}

pub fn taken(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<crate::Taken>, Error> {
    TAKEN.row_of(ctx, program, &link)
}

pub fn written(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<Option<u64>>, Error> {
    WRITTEN.row_of(ctx, program, &link)
}

pub fn since(ctx: &QueryCtx, program: &str, link: LinkId, mine: &Taken) -> Result<u64, Error> {
    Ok(STOOD.row_of(ctx, program, &link)?.unwrap_or(mine.at))
}

pub fn repeated(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<bool, Error> {
    REPEATED.row_of(ctx, program, &link)
}

/// Whether crosspond moves this link's row as an epoch opens: a run that can but wait for the other
/// end may end, and is started again by then.
pub fn looked_at_again(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<bool, Error> {
    let next = NEXT_LOOK.row_of(ctx, program)?;
    let booked = next.is_some_and(|look| look.at >= ctx.env().height);
    Ok(booked && AGAIN.row_of(ctx, program, &link)?.is_some())
}

pub fn behind(theirs: Option<&Taken>, since: u64) -> bool {
    theirs.is_none_or(|taken| taken.reported < Some(since))
}

pub(crate) fn epoch_length(ours: Option<Genesis>, theirs: u64) -> u64 {
    let length = ours.and_then(|genesis| genesis.epoch_length);
    length.unwrap_or(theirs).max(1)
}

pub(crate) fn epoch_passed(ours: Option<Genesis>, theirs: u64, from: u64, to: u64) -> bool {
    let length = epoch_length(ours, theirs);
    from / length < to / length
}

fn before_this_epoch(
    ctx: &QueryCtx,
    program: &str,
    of: LinkId,
    written: u64,
) -> Result<bool, Error> {
    let theirs = link(ctx, program, of)?.map_or(1, |link| link.epoch_length);
    let height = ctx.env().height;
    Ok(epoch_passed(
        genesis(ctx, program)?,
        theirs,
        written,
        height,
    ))
}

fn last_letters(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Vec<Wrote>, Error> {
    let rows = WROTE.rows_of(ctx, program, WROTE.prefix_of(&link))?;
    Ok(rows.into_iter().map(|(_, wrote)| wrote).collect())
}

pub(crate) fn told_last(letters: Vec<Wrote>, at: u64) -> Option<u64> {
    let telling = letters.into_iter().filter(|wrote| wrote.at == Some(at));
    telling.map(|wrote| wrote.height).max()
}

pub fn written_this_epoch(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    letter: &[u8; 32],
) -> Result<bool, Error> {
    let letters = last_letters(ctx, program, link)?.into_iter();
    let same = letters.filter(|wrote| wrote.letter == *letter);
    match same.map(|wrote| wrote.height).max() {
        Some(written) => Ok(!before_this_epoch(ctx, program, link, written)?),
        None => Ok(false),
    }
}

pub fn unheard(ctx: &QueryCtx, program: &str, link: LinkId, mine: &Taken) -> Result<bool, Error> {
    let Some(told) = told_last(last_letters(ctx, program, link)?, mine.at) else {
        return Ok(false);
    };
    let theirs = reported(ctx, program, link)?.map(|(_, taken)| taken);
    let lacks_it = behind(theirs.as_ref(), since(ctx, program, link, mine)?);
    Ok(lacks_it && before_this_epoch(ctx, program, link, told)?)
}

pub fn stands(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<u64>, Error> {
    let Some(network) = STANDS.row_of(ctx, program)? else {
        return Ok(None);
    };
    let link = STANDS_FROM.row_of(ctx, program, &link)?;
    Ok(Some(network.max(link.unwrap_or(0))))
}

pub fn told_from(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<u64>, Error> {
    let roles = SPOKE.row_of(ctx, program)?.unwrap_or(0);
    Ok(stands(ctx, program, link)?.map(|from| from.max(roles)))
}

pub fn stuck(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    way: crate::Way,
    halo: &[u8],
) -> Result<Option<String>, Error> {
    match way {
        crate::Way::Writing | crate::Way::Away => {
            crate::state::UNWRITTEN.row_of(ctx, program, &(link, halo.to_vec()))
        }
        crate::Way::Reading => crate::state::STUCK.row_of(ctx, program, &(link, way as u8)),
    }
}

pub fn is_away(ctx: &QueryCtx, program: &str, link: LinkId, halo: &[u8]) -> Result<bool, Error> {
    crate::state::AWAY.row_of(ctx, program, &(link, halo.to_vec()))
}

pub fn formats_told(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<Version>, Error> {
    FORMATS.row_of(ctx, program, &link)
}

pub fn untold(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<bool, Error> {
    UNTOLD.row_of(ctx, program, &link)
}

pub fn written_at(ctx: &QueryCtx, program: &str, row: &[u8]) -> Result<Option<u64>, Error> {
    crate::state::WRITTEN_AT.row_of(ctx, program, &row.to_vec())
}

pub fn owes(ctx: &QueryCtx, program: &str, to: LinkId, seq: u64) -> Result<bool, Error> {
    Ok(OUTBOX.row_of(ctx, program, &(to, seq))?.is_some())
}

pub fn letters(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
) -> Result<Option<crate::Letters>, Error> {
    LETTERS.row_of(ctx, program, &link)
}

pub fn row(ctx: &QueryCtx, program: &str, key: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
    store::placed_row(ctx, program, key)
}

pub fn reported(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
) -> Result<Option<(u64, crate::Taken)>, Error> {
    REPORTED.row_of(ctx, program, &link)
}

/// Each network this one connects with by its address.
pub fn connecting(ctx: &QueryCtx, program: &str) -> Result<Vec<(NetworkId, Connecting)>, Error> {
    let scan = CONNECTING.prefix_of(&()).limit(u64::from(MAX_PAGE));
    CONNECTING.rows_of(ctx, program, scan)
}

pub fn connecting_with(
    ctx: &QueryCtx,
    program: &str,
    network: NetworkId,
) -> Result<Option<Connecting>, Error> {
    CONNECTING.row_of(ctx, program, &network)
}

/// What this network asks another for, while it connects with it.
pub fn asks(ctx: &QueryCtx, program: &str, network: NetworkId) -> Result<Option<Asks>, Error> {
    ASKS.row_of(ctx, program, &network)
}

/// Whether this network keeps another out.
pub fn keeps_out(ctx: &QueryCtx, program: &str, network: NetworkId) -> Result<bool, Error> {
    Ok(REFUSED.row_of(ctx, program, &network)?.is_some())
}

/// Whether what the network at a link's other end says there it lets this one use is news here.
pub fn lets_news(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    height: u64,
    said: Option<&Allows>,
) -> Result<bool, Error> {
    let Some(row) = LINKS.row_of(ctx, program, &link)? else {
        return Ok(false);
    };
    let theirs = THEIRS.row_of(ctx, program, &row.network)?;
    Ok(theirs.is_none_or(|(kept, theirs)| kept < height && said != Some(&theirs)))
}

pub fn link(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<Link>, Error> {
    Ok(LINKS.row_of(ctx, program, &link)?.map(link_of))
}

pub fn outbound(
    ctx: &QueryCtx,
    program: &str,
    to: LinkId,
    after: u64,
    limit: Option<u32>,
) -> Result<Owed, Error> {
    let limit = page(limit);
    let range = OUTBOX.prefix_of(&to).after(OUTBOX.key(&(to, after)));
    let rows = OUTBOX.rows_of(ctx, program, range.limit(limit + 1))?;
    Ok(owed_page(
        rows.into_iter().map(|(_, packet)| packet).collect(),
        limit,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered {
    pub seq: u64,
    pub at: Option<u64>,
}

pub fn answered(ctx: &QueryCtx, program: &str, from: LinkId) -> Result<Vec<Answered>, Error> {
    let receipts = RECEIPTS.rows_of(ctx, program, RECEIPTS.prefix_of(&from))?;
    let heights: BTreeMap<_, _> = SETTLED_AT
        .rows_of(ctx, program, SETTLED_AT.prefix_of(&from))?
        .into_iter()
        .collect();
    Ok(receipts
        .into_iter()
        .filter(|(_, result)| result.is_some())
        .map(|(key, _)| Answered {
            seq: key.1,
            at: heights.get(&key).copied(),
        })
        .collect())
}

/// The links a relay has something to do for: those that are open, and those closed of which the other
/// end is still to be told.
pub fn live_links(ctx: &QueryCtx, program: &str) -> Result<Vec<LinkId>, Error> {
    let open = OPEN_TO.rows_of(ctx, program, OPEN_TO.prefix_of(&()))?;
    let mut live: Vec<LinkId> = open.into_iter().map(|(_, link)| link).collect();
    live.extend(UNTOLD.rows_of(ctx, program, UNTOLD.prefix_of(&()))?);
    live.sort_unstable();
    Ok(live)
}

pub fn relays_of(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Vec<Relay>, Error> {
    Ok(RELAYS.row_of(ctx, program, &link)?.unwrap_or_default())
}

pub fn low(ctx: &QueryCtx, program: &str, to: LinkId) -> Result<Option<u64>, Error> {
    let newest = LOWS.rows_of(ctx, program, LOWS.prefix_of(&to).reverse().limit(1))?;
    Ok(newest.first().map(|(_, n)| *n))
}

pub fn paired(
    ctx: &QueryCtx,
    program: &str,
    network: NetworkId,
    peer: LinkId,
    after: Option<[u8; 32]>,
) -> Result<(Vec<LinkId>, Option<[u8; 32]>), Error> {
    let mut scan = PAIRED.prefix_of(&(network, peer));
    if let Some(after) = after {
        scan = scan.after(PAIRED.key(&(network, peer, after)));
    }
    let page = usize::try_from(MAX_PAGE).unwrap_or(usize::MAX);
    let mut rows = PAIRED.rows_of(ctx, program, scan.limit(u64::from(MAX_PAGE) + 1))?;
    let more = rows.len() > page;
    rows.truncate(page);
    let next = match more {
        true => rows.last().map(|((_, _, pinned), _)| *pinned),
        false => None,
    };
    Ok((rows.into_iter().map(|(_, link)| link).collect(), next))
}

pub fn opened(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<Opened>, Error> {
    OPENED.row_of(ctx, program, &link)
}

pub fn reads(ctx: &QueryCtx, program: &str) -> Result<Option<u8>, Error> {
    READS.row_of(ctx, program)
}

pub fn peer_reads(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Option<u8>, Error> {
    PEER_READS.row_of(ctx, program, &link)
}

pub fn waiting(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    after: Option<AccountNumber>,
) -> Result<Waits, Error> {
    let mut scan = AWAITED.prefix_of(&link);
    if let Some(after) = after {
        scan = scan.after(AWAITED.key(&(link, after)));
    }
    let rows = AWAITED.rows_of(ctx, program, scan.limit(u64::from(MAX_PAGE) + 1))?;
    Ok(waits(rows, u64::from(MAX_PAGE)))
}

pub fn spoken(ctx: &QueryCtx, program: &str, role: &str) -> Result<Option<Vec<Version>>, Error> {
    SPOKEN.row_of(ctx, program, &role.to_owned())
}

pub fn every_link(ctx: &QueryCtx, program: &str, role: &str) -> Result<Option<EveryLink>, Error> {
    EVERY_LINK.row_of(ctx, program, &role.to_owned())
}

pub fn spoken_roles(ctx: &QueryCtx, program: &str) -> Result<Vec<String>, Error> {
    let mut roles = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let mut scan = SPOKEN.prefix_of(&());
        if let Some(after) = &after {
            scan = scan.after(SPOKEN.key(after));
        }
        let rows = SPOKEN.rows_of(ctx, program, scan.limit(u64::from(MAX_PAGE)))?;
        let more = rows.len() == usize::try_from(MAX_PAGE).unwrap_or(usize::MAX);
        after = rows.last().map(|(role, _)| role.clone());
        roles.extend(rows.into_iter().map(|(role, _)| role));
        if !more {
            return Ok(roles);
        }
    }
}

pub fn hears(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    role: &str,
    height: u64,
    versions: &[Version],
) -> Result<bool, Error> {
    let waits = waits_to_hear(ctx, program, link, role)?;
    if let Some(kept) = HEARD.row_of(ctx, program, &(link, role.to_owned()))? {
        let another = waits || kept.versions != versions;
        return Ok(another && kept.height <= height);
    }
    let network = LINKS.row_of(ctx, program, &link)?.map(|row| row.network);
    let is_open = match network {
        Some(network) => may_use(ctx, program, &network, role)?,
        None => false,
    };
    Ok(waits || is_open)
}

fn may_use(ctx: &QueryCtx, program: &str, network: &NetworkId, role: &str) -> Result<bool, Error> {
    if CLOSING.row_of(ctx, program)?.is_some() {
        return Ok(false);
    }
    let allows = ALLOWS.row_of(ctx, program, network)?;
    let by_its_list = allows.is_some_and(|allows| allows.lets(role));
    let to_all = every_link(ctx, program, role)?;
    Ok(by_its_list || to_all.is_some_and(|open| crate::queries::fills(ctx, role, &open)))
}

pub fn hearing(ctx: &QueryCtx, program: &str, link: LinkId) -> Result<Vec<String>, Error> {
    let scan = HEARING.prefix_of(&link).limit(u64::from(MAX_PAGE));
    let rows = HEARING.rows_of(ctx, program, scan)?;
    Ok(rows.into_iter().map(|(_, role)| role).collect())
}

pub fn waits_to_hear(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    role: &str,
) -> Result<bool, Error> {
    HEARING.row_of(ctx, program, &(link, role.to_owned()))
}

pub fn waits_for_record(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    version: Version,
) -> Result<bool, Error> {
    Ok(RECORDING.row_of(ctx, program, &(link, version))?.is_some())
}

pub fn waits_for_picture(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    account: AccountNumber,
) -> Result<bool, Error> {
    Ok(AWAITED.row_of(ctx, program, &(link, account))?.is_some())
}

pub fn recording(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
) -> Result<Vec<(String, Version)>, Error> {
    let scan = RECORDING.prefix_of(&link).limit(u64::from(MAX_PAGE));
    let rows = RECORDING.rows_of(ctx, program, scan)?;
    Ok(rows
        .into_iter()
        .map(|((_, version), role)| (role, version))
        .collect())
}

pub fn open(ctx: &QueryCtx, program: &str) -> Result<Vec<u64>, Error> {
    let scan = UNCLAIMED.prefix_of(&()).limit(u64::from(MAX_PAGE));
    UNCLAIMED.rows_of(ctx, program, scan)
}

pub fn claims(ctx: &QueryCtx, program: &str, key: &[u8]) -> Result<Vec<u64>, Error> {
    let scan = CLAIMS.prefix_of(&key.to_vec()).limit(u64::from(MAX_PAGE));
    let rows = CLAIMS.rows_of(ctx, program, scan)?;
    Ok(rows.into_iter().map(|(_, request)| request).collect())
}

pub fn carriage(ctx: &QueryCtx, program: &str, request: u64) -> Result<Option<Carriage>, Error> {
    CARRIAGES.row_of(ctx, program, &request)
}

pub fn proven_height(header: &crate::Header) -> Result<u64, Error> {
    light::proven_height(header)
}

pub fn relays_news(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    height: u64,
    halos: &[Relay],
) -> Result<bool, Error> {
    let kept = crate::state::RELAYED.row_of(ctx, program, &link)?;
    let newer = kept.is_none_or(|kept| kept < height);
    Ok(newer && relays_of(ctx, program, link)? != crate::admit::dialed(halos.to_vec())?)
}

pub fn moved(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    headers: &[crate::Header],
    rows: &Rows,
) -> Result<Vec<Relay>, Error> {
    let Rows {
        height,
        header,
        rows,
    } = rows;
    let told_there = untold(ctx, program, link)?;
    let row = LINKS
        .row_of(ctx, program, &link)?
        .filter(|row| told_there || !row.closed)
        .ok_or_else(|| no_open(link))?;
    let root = root_at(ctx, row, headers.iter().chain(header), *height)?;
    let halos = rows
        .iter()
        .find(|row| Place::of(&row.key) == Some(Place::Halos))
        .ok_or_else(|| invalid("a relay proves it is one with its network's Halos"))?;
    light::held(&root, &halos.key, &halos.value, &halos.proof, Place::Halos)?;
    let halos: Vec<Relay> = abi::open::read(&halos.value).unwrap_or_default();
    match relays_news(ctx, program, link, *height, &halos)? {
        true => crate::admit::dialed(halos),
        false => relays_of(ctx, program, link),
    }
}

fn no_open(link: LinkId) -> Error {
    not_found(format!("no open link {link}"))
}

fn root_at<'a>(
    ctx: &QueryCtx,
    mut row: LinkRow,
    headers: impl IntoIterator<Item = &'a Header>,
    height: u64,
) -> Result<[u8; 32], Error> {
    for header in headers {
        let checked = light::check(ctx, &row, header)?;
        row.trusted = checked.trusted;
        row.header = Some(checked.header);
    }
    let held = row.header.filter(|held| held.height == height);
    held.map(|held| held.root)
        .ok_or_else(|| stale(format!("no header of height {height} came with its proofs")))
}

pub fn offered(
    ctx: &QueryCtx,
    program: &str,
    link: LinkId,
    fetcher: &[u8],
    request: u64,
    asking: &Rows,
) -> Result<BlobId, Error> {
    let ours = LINKS
        .row_of(ctx, program, &link)?
        .filter(|row| !row.closed)
        .ok_or_else(|| no_open(link))?;
    let period = PERIODS.row_of(ctx, program, &link)?;
    let since = SINCE.row_of(ctx, program, &link)?;
    unlapsed(&ours, period, since, ctx.env().time)?;
    let peer = peer_of(link, &ours)?;
    let network = ours.network;
    let root = root_at(ctx, ours, &asking.header, asking.height)?;
    let place = Place::Carriage { request };
    let row = |row: &&Row| Place::of(&row.key).as_ref() == Some(&place);
    let Some(Row { key, value, proof }) = asking.rows.iter().find(row) else {
        return Err(invalid(format!(
            "the ask proves no row of request {request}"
        )));
    };
    light::held(&root, key, value, proof, &place)?;
    let asked: Carriage = proven::read(&place, value)?;
    if asked.link != peer {
        return Err(invalid(format!(
            "request {request} asks over link {} of the other network, not over link {peer}, the other end of link {link}",
            asked.link
        )));
    }
    let claimed_by_fetcher =
        matches!(&asked.state, Carrying::Claimed { key } if key.as_slice() == fetcher);
    if !claimed_by_fetcher {
        return Err(unauthorized(format!(
            "request {request} is {:?}, not claimed by the halo whose stream asks",
            asked.state
        )));
    }
    if !may_use(ctx, program, &network, &asked.port)? {
        return Err(unauthorized(format!(
            "the role {} is shut here to the network at the other end of link {link}, so nothing offered for it is handed over until its people open it again",
            asked.port
        )));
    }
    let offer = OFFERS.row_of(ctx, program, &offer_key(link, &asked.port, &asked.blob))?;
    if offer != Some((asked.blob, asked.len)) {
        return Err(not_found(format!(
            "this network offers no {:?} of {} bytes to link {link} for {}",
            asked.blob, asked.len, asked.port
        )));
    }
    Ok(asked.blob)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taking {
    LetIn,
    Waits,
}

/// Whether a join is taken, and whether it is let in or only waits for a yes.
pub fn admits(ctx: &QueryCtx, program: &str, op: Op, ours: &[Vec<u8>]) -> Result<Taking, Error> {
    let joining = Joining::of(op)?;
    let network = joining.proves.network;
    let mut links = Vec::new();
    for (_, id) in OPEN_TO.rows_of(ctx, program, OPEN_TO.prefix_of(&network))? {
        if let Some(row) = LINKS.row_of(ctx, program, &id)? {
            links.push(Stands {
                id,
                row,
                since: SINCE.row_of(ctx, program, &id)?,
                period: PERIODS.row_of(ctx, program, &id)?,
            });
        }
    }
    let line = LINE.rows_of(ctx, program, LINE.prefix_of(&()))?;
    let held = Held {
        position: POSITION.row_of(ctx, program)?.unwrap_or(Position::Shut),
        home: home(ctx, program)?,
        ours: pinned(ctx, &light::seated(ours)?),
        kept_out: keeps_out(ctx, program, network)?,
        allows: ALLOWS.row_of(ctx, program, &network)?.unwrap_or_default(),
        links,
        knock: KNOCKS.row_of(ctx, program, &network)?,
        waiting: line.len(),
    };
    let paired = |pairing: &_| Ok(PAIRED.row_of(ctx, program, pairing)?.is_some());
    let admitted = admitted(ctx, joining, held, paired)?;
    Ok(match admitted.by {
        By::Asking => Taking::Waits,
        By::Link(_) | By::Name | By::Door => Taking::LetIn,
    })
}
