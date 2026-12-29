//! Protocol roles across links: the versions each protocol role speaks here with the height they
//! changed at, the roles their programs take from every link, those a link proved it speaks, and the
//! blobs a protocol role's program offers or asks for over a link, each request claimed by one halo
//! here and ended Received, Failed or Cancelled: the row goes once the program that asked takes the
//! news, or cancels it. Beside them, what this network's halos keep of the letters they write and
//! read: the letter written last, the newest format they read and why a way is stuck. While all of
//! them find the other network's computers away, each packet that waits is said to, once.
use std::collections::BTreeSet;

use ::program::{
    Error, ExecCtx, Origin, Outcome, ProgramId, QueryCtx, Reply as Wanted, code, invalid,
    not_found, stale, unauthorized, wrong_state,
};

use awaits_contract::WorkEnd;

use super::ends::{Work, ends, starts};
use super::{again, not_yet, open_link, open_or_untold, peer_of};
use crate::queries::{every_link, fills, open_to_every_link, speaking};
use crate::state::{
    ASKED, ASKED_WHOLE, AWAY, CARRIAGES, CLAIMS, EVERY_LINK, FORMATS, HALOS, HEARD, HEARING, Heard,
    JOINED, NEXT_CARRIAGE, OFFERS, OUTBOX, PORTS, REPEATED, SAID, SAID_AWAY, SPOKE, SPOKEN, STUCK,
    TELLING, UNCLAIMED, UNSPOKEN, UNWRITTEN, WRITTEN, WRITTEN_AT, WROTE, Wrote, written_now,
};
use crate::{
    Carriage, Carried, Carrying, EveryLink, LinkId, OpenedBy, Relay, Stood, Version, Way,
    is_protocol_role,
};
use crate::{announced, hosts};
use abi::BlobId;

pub(super) fn protocol_role(role: &str) -> Result<(), Error> {
    if is_protocol_role(role) {
        return Ok(());
    }
    Err(invalid(format!(
        "{role:?} is no protocol role: a protocol role is named crosspond/<name>"
    )))
}

pub(super) fn sent_by_port(ctx: &QueryCtx, port: &str) -> Result<ProgramId, Error> {
    protocol_role(port)?;
    let env = ctx.env();
    let Some(bound) = env.roles.get(port).cloned() else {
        return Err(not_found(format!("no program fills the {port} role here")));
    };
    let by_port = matches!(&env.origin, Origin::Program(sender) if *sender == bound);
    if !by_port {
        return Err(unauthorized(format!(
            "only {bound}, the program bound to the {port} role, speaks for it to crosspond, not {:?}",
            env.origin
        )));
    }
    Ok(bound)
}

pub(crate) fn unkept(op: &str, instead: &str) -> Result<(), Error> {
    Err(wrong_state(format!(
        "crosspond keeps no {op} any more: {instead}"
    )))
}

pub(crate) fn wrote(
    ctx: &ExecCtx,
    link: LinkId,
    letter: [u8; 32],
    stood: Option<Stood>,
) -> Result<(), Error> {
    let key = (link, our_halo(ctx)?);
    open_or_untold(ctx, link)?;
    let height = ctx.env().height;
    let before = WROTE.get(ctx, &key)?.and_then(|wrote| wrote.at);
    let at = stood.as_ref().map(|stood| stood.at).or(before);
    WROTE.put(ctx, &key, &Wrote { letter, at, height });
    if let Some(stood) = stood {
        WRITTEN.put(ctx, &link, &stood.reported);
        REPEATED.remove(ctx, &link);
    }
    again::wait(ctx, link)
}

pub(crate) fn told(ctx: &ExecCtx, link: LinkId, newest: Version) -> Result<(), Error> {
    our_halo(ctx)?;
    open_link(ctx, link)?;
    if FORMATS.get(ctx, &link)? == Some(newest) {
        return Ok(());
    }
    FORMATS.put(ctx, &link, &newest);
    super::standing::tell_anew(ctx, link)
}

pub(crate) fn stuck(
    ctx: &ExecCtx,
    link: LinkId,
    way: Way,
    why: Option<String>,
) -> Result<(), Error> {
    let halo = our_halo(ctx)?;
    super::link(ctx, link)?;
    match (way, why) {
        (Way::Writing | Way::Away, Some(why)) => {
            open_or_untold(ctx, link)?;
            let key = (link, halo);
            UNWRITTEN.put(ctx, &key, &why);
            match way {
                Way::Away => AWAY.insert(ctx, &key),
                Way::Writing | Way::Reading => AWAY.remove(ctx, &key),
            }
            say_away(ctx, link)?;
            again::wait(ctx, link)?;
        }
        (Way::Writing | Way::Away, None) => {
            let key = (link, halo);
            UNWRITTEN.remove(ctx, &key);
            AWAY.remove(ctx, &key);
        }
        (Way::Reading, Some(why)) => STUCK.put(ctx, &(link, way as u8), &why),
        (Way::Reading, None) => STUCK.remove(ctx, &(link, way as u8)),
    }
    Ok(())
}

fn is_away(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    let speaking = HALOS.get(ctx)?.unwrap_or_default();
    let mut tried = speaking.iter().map(|halo| (link, halo.key.clone()));
    Ok(!speaking.is_empty() && tried.all(|key| AWAY.has(ctx, &key)))
}

/// As a halo that had not found a link's other end away speaks for this network no more, the ones left
/// may all have.
pub(super) fn say_each_away(ctx: &ExecCtx) -> Result<(), Error> {
    let found = AWAY.all(ctx)?;
    let links: BTreeSet<LinkId> = found.into_iter().map(|(link, _)| link).collect();
    links.into_iter().try_for_each(|link| say_away(ctx, link))
}

pub(super) fn say_away(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    let says = is_away(ctx, link)? && !super::link(ctx, link)?.closed;
    if !says {
        return Ok(());
    }
    let said = SAID_AWAY.get(ctx, &link)?.unwrap_or(0);
    let unsaid = OUTBOX.prefix_of(&link).after(OUTBOX.key(&(link, said)));
    let owed = OUTBOX.scan(ctx, unsaid)?;
    let waiting: Vec<u64> = owed.into_iter().map(|((_, seq), _)| seq).collect();
    if let Some(last) = waiting.last() {
        SAID_AWAY.put(ctx, &link, last);
        announced::away(ctx, link, &waiting);
    }
    Ok(())
}

pub(crate) fn letters(
    ctx: &ExecCtx,
    link: LinkId,
    known: Vec<Version>,
    met: Option<Version>,
) -> Result<(), Error> {
    our_halo(ctx)?;
    let closed = super::link(ctx, link)?.closed;
    let most = usize::try_from(crate::MAX_PAGE).unwrap_or(usize::MAX);
    if known.len() > most {
        return Err(invalid(format!(
            "a link's other end is kept knowing at most {most} letter formats, not {}",
            known.len()
        )));
    }
    let met_known = met.is_none_or(|met| known.contains(&met));
    if !met_known {
        return Err(invalid(
            "the format both ends write is one the other end knows",
        ));
    }
    let before = crate::state::LETTERS.get(ctx, &link)?;
    let met_before = before.and_then(|letters| letters.met);
    crate::state::LETTERS.put(ctx, &link, &crate::Letters { known, met });
    let writes_as_before = closed || met == met_before;
    match writes_as_before {
        true => Ok(()),
        false => super::standing::tell_anew(ctx, link),
    }
}

pub(super) fn our_halo(ctx: &QueryCtx) -> Result<Vec<u8>, Error> {
    let key = ctx.env().signer()?;
    let named = hosts::named(ctx)?.iter().any(|halo| halo.key == key);
    if !named {
        return Err(unauthorized(
            "only a computer that carries this network's links does this, and Halos doesn't name this one",
        ));
    }
    if !hosts::runs(ctx, &key)? {
        return Err(unauthorized(
            "this computer is named in Halos and runs crosspond no more, so it carries nothing: its owner places it there again with halo's PlaceOn",
        ));
    }
    Ok(key)
}

pub(crate) fn offer_key(link: LinkId, port: &str, blob: &BlobId) -> (LinkId, String, Vec<u8>) {
    (link, port.to_owned(), abi::encode(blob))
}

fn carriage(ctx: &QueryCtx, request: u64) -> Result<Carriage, Error> {
    CARRIAGES
        .get(ctx, &request)?
        .ok_or_else(|| not_found(format!("no request {request}")))
}

fn tell_of_links(ctx: &ExecCtx, open: &EveryLink, link: Option<LinkId>) {
    let op = [open.told.clone(), abi::encode(&link)].concat();
    ctx.emit_raw(open.program.clone(), op, Wanted::Wanted);
}

fn taken_from_every_link(ctx: &ExecCtx, role: &str) -> Result<(), Error> {
    let (now, key) = (every_link(ctx, role)?, role.to_owned());
    if now == EVERY_LINK.get(ctx, &key)? {
        return Ok(());
    }
    match now {
        Some(open) => {
            EVERY_LINK.put(ctx, &key, &open);
            tell_of_links(ctx, &open, None);
        }
        None => EVERY_LINK.remove(ctx, &key),
    }
    Ok(())
}

pub(super) fn paired(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    announced::linked(ctx, link, open_link(ctx, link)?.network);
    for (_, open) in open_to_every_link(ctx)? {
        tell_of_links(ctx, &open, Some(link));
    }
    Ok(())
}

pub(crate) fn spoken(ctx: &ExecCtx, role: String) -> Result<(), Error> {
    protocol_role(&role)?;
    taken_from_every_link(ctx, &role)?;
    let held = SPOKEN.get(ctx, &role)?;
    let now = match (speaking(ctx, &role)?, &held) {
        (Some(versions), _) => Some(versions),
        (None, held) => held.as_ref().map(|_| Vec::new()),
    };
    let dated = WRITTEN_AT.has(ctx, &SPOKEN.key(&role));
    let told_from_then = now == held && dated;
    if told_from_then {
        return Ok(());
    }
    if let Some(versions) = now {
        SPOKEN.put(ctx, &role, &versions);
        written_now(ctx, SPOKEN.key(&role));
        SPOKE.put(ctx, &ctx.env().height);
    }
    if !dated {
        let told = SAID.all(ctx)?.into_iter().map(|(key, _)| key);
        for key in told.filter(|(_, told)| *told == role) {
            SAID.remove(ctx, &key);
        }
    }
    Ok(())
}

pub(super) fn heard(
    ctx: &ExecCtx,
    link: LinkId,
    role: &str,
    height: u64,
    versions: Vec<Version>,
) -> Result<(), Error> {
    protocol_role(role)?;
    let key = (link, role.to_owned());
    let held = HEARD.get(ctx, &key)?;
    let hears = open_to(ctx, link, role)? || HEARING.has(ctx, &key) || held.is_some();
    if !hears {
        return Err(wrong_state(format!(
            "this network hears no {role} from link {link}: it keeps what a link speaks only for a role open to that link, one it asks it for with Learn or already keeps"
        )));
    }
    if let Some(newer) = held.as_ref().filter(|held| held.height > height) {
        return Err(stale(format!(
            "link {link} proved what it speaks in {role} at height {}, past height {height}",
            newer.height
        )));
    }
    let before = held.map(|held| held.versions).unwrap_or_default();
    super::learning::heard_versions(ctx, link, role, &before, &versions);
    HEARING.remove(ctx, &key);
    UNSPOKEN.remove(ctx, &key);
    HEARD.put(ctx, &key, &Heard { height, versions });
    Ok(())
}

pub(crate) fn unspoken(ctx: &ExecCtx, link: LinkId, role: String) -> Result<(), Error> {
    our_halo(ctx)?;
    let key = (link, role);
    if !HEARING.has(ctx, &key) {
        return Err(not_found(format!(
            "this network waits to hear no {} from link {link}",
            key.1
        )));
    }
    HEARING.remove(ctx, &key);
    UNSPOKEN.insert(ctx, &key);
    Ok(())
}

pub(crate) fn open_to(ctx: &QueryCtx, link: LinkId, role: &str) -> Result<bool, Error> {
    Ok(opened_by(ctx, link, role)?.is_some())
}

pub(crate) fn opened_by(
    ctx: &QueryCtx,
    link: LinkId,
    role: &str,
) -> Result<Option<OpenedBy>, Error> {
    let ported = PORTS
        .get(ctx, &role.to_owned())?
        .is_some_and(|links| links.contains(&link));
    if ported {
        return Ok(Some(OpenedBy::Name));
    }
    if joined_to(ctx, link, role)? {
        return Ok(Some(OpenedBy::Door));
    }
    Ok(to_every_link(ctx, role)?.map(|_| OpenedBy::Program))
}

fn to_every_link(ctx: &QueryCtx, role: &str) -> Result<Option<EveryLink>, Error> {
    let kept = EVERY_LINK.get(ctx, &role.to_owned())?;
    Ok(kept.filter(|open| fills(ctx, role, open)))
}

pub(super) fn waits_for_the_first_sent(
    ctx: &ExecCtx,
    link: LinkId,
    role: &str,
) -> Result<(), Error> {
    let key = (link, role.to_owned());
    let answered = HEARD.has(ctx, &key) || UNSPOKEN.has(ctx, &key);
    let asks = !answered && to_every_link(ctx, role)?.is_some();
    if asks {
        HEARING.insert(ctx, &key);
    }
    Ok(())
}

fn joined_to(ctx: &QueryCtx, link: LinkId, role: &str) -> Result<bool, Error> {
    Ok(JOINED
        .get(ctx, &link)?
        .is_some_and(|roles| roles.iter().any(|joined| joined == role)))
}

pub(crate) fn joined(ctx: &ExecCtx, link: LinkId, roles: &[String]) {
    for role in roles.iter().filter(|role| is_protocol_role(role)) {
        HEARING.insert(ctx, &(link, role.clone()));
    }
}

pub(crate) fn ported(
    ctx: &ExecCtx,
    role: &str,
    before: &[LinkId],
    after: &[LinkId],
) -> Result<(), Error> {
    if !is_protocol_role(role) {
        return Ok(());
    }
    let shuts_out = after.is_empty() || before.iter().any(|link| !after.contains(link));
    let to_all = to_every_link(ctx, role)?.filter(|_| shuts_out);
    if let Some(EveryLink { program, .. }) = to_all {
        return Err(wrong_state(format!(
            "{program} takes {role} from every linked network by its own code, so a port shuts no link out of it: only other code or another program in the role does, or closing the link"
        )));
    }
    for link in before.iter().filter(|link| !after.contains(link)) {
        if !joined_to(ctx, *link, role)? {
            HEARING.remove(ctx, &(*link, role.to_owned()));
        }
    }
    for link in after.iter().filter(|link| !before.contains(link)) {
        HEARING.insert(ctx, &(*link, role.to_owned()));
    }
    Ok(())
}

pub(crate) fn offer(
    ctx: &ExecCtx,
    link: LinkId,
    port: String,
    blobs: Vec<(BlobId, u64)>,
) -> Result<(), Error> {
    sent_by_port(ctx, &port)?;
    open_link(ctx, link)?;
    for (blob, len) in blobs {
        let held = ctx.blob_stat(blob).is_some_and(|header| header.len == len);
        if !held {
            return Err(not_found(format!(
                "{blob:?} of {len} bytes is not held here: offer only a held blob, by its length"
            )));
        }
        OFFERS.put(ctx, &offer_key(link, &port, &blob), &(blob, len));
    }
    Ok(())
}

pub(crate) fn withdraw(
    ctx: &ExecCtx,
    link: LinkId,
    port: String,
    blobs: Vec<BlobId>,
) -> Result<(), Error> {
    sent_by_port(ctx, &port)?;
    for blob in blobs {
        OFFERS.remove(ctx, &offer_key(link, &port, &blob));
    }
    Ok(())
}

pub(crate) struct Requesting {
    pub(crate) link: LinkId,
    pub(crate) port: String,
    pub(crate) blob: BlobId,
    pub(crate) len: u64,
    pub(crate) told: Option<Vec<u8>>,
}

pub(crate) fn request(ctx: &ExecCtx, requesting: Requesting) -> Result<(), Error> {
    let Requesting {
        link,
        port,
        blob,
        len,
        told,
    } = requesting;
    let program = sent_by_port(ctx, &port)?;
    if !matches!(blob, BlobId::Sha256(_)) {
        return Err(invalid(format!(
            "{blob:?} is no sha256 id: a blob carried over a link is asked for by its sha256 id"
        )));
    }
    let row = open_link(ctx, link)?;
    peer_of(link, &row)?;
    let request = NEXT_CARRIAGE.get(ctx)?.unwrap_or(1);
    let next = request
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "crosspond has numbered its last request"))?;
    NEXT_CARRIAGE.put(ctx, &next);
    let carriage = Carriage {
        link,
        port,
        blob,
        len,
        program,
        told,
        state: Carrying::Open,
    };
    CARRIAGES.put(ctx, &request, &carriage);
    UNCLAIMED.insert(ctx, &request);
    ASKED.insert(ctx, &(link, request));
    ctx.set_return_data(abi::encode(&request));
    starts(ctx, &Work::Request(request))
}

pub(crate) fn claim(ctx: &ExecCtx, request: u64) -> Result<(), Error> {
    let key = our_halo(ctx)?;
    let mut taken = carriage(ctx, request)?;
    if taken.state != Carrying::Open {
        return Err(wrong_state(format!(
            "request {request} is {:?}: only an open request is claimed",
            taken.state
        )));
    }
    taken.state = Carrying::Claimed { key: key.clone() };
    UNCLAIMED.remove(ctx, &request);
    CLAIMS.insert(ctx, &(key, request));
    CARRIAGES.put(ctx, &request, &taken);
    written_now(ctx, CARRIAGES.key(&request));
    Ok(())
}

fn claimed_by(ctx: &QueryCtx, request: u64, key: &[u8]) -> Result<Carriage, Error> {
    let taken = carriage(ctx, request)?;
    let ours = matches!(&taken.state, Carrying::Claimed { key: claimant } if claimant == key);
    if !ours {
        return Err(unauthorized(format!(
            "request {request} is {:?}, not claimed by this halo",
            taken.state
        )));
    }
    Ok(taken)
}

pub(crate) fn received(ctx: &ExecCtx, request: u64) -> Result<(), Error> {
    let key = our_halo(ctx)?;
    let taken = claimed_by(ctx, request, &key)?;
    let held = ctx
        .blob_stat(taken.blob)
        .is_some_and(|header| header.len == taken.len);
    if !held {
        return Err(not_yet(format!(
            "{:?} is not held on this network yet: request {request} is received once blobs holds it",
            taken.blob
        )));
    }
    ended(ctx, request, taken, Carrying::Received)
}

pub(crate) fn failed(ctx: &ExecCtx, request: u64, why: String) -> Result<(), Error> {
    let key = our_halo(ctx)?;
    let taken = claimed_by(ctx, request, &key)?;
    ended(ctx, request, taken, Carrying::Failed { why })
}

pub(crate) fn cancel(ctx: &ExecCtx, request: u64) -> Result<(), Error> {
    let taken = carriage(ctx, request)?;
    let env = ctx.env();
    let by_asker = matches!(&env.origin, Origin::Program(sender) if *sender == taken.program);
    if !by_asker {
        return Err(unauthorized(format!(
            "only {}, which asked, cancels request {request}, not {:?}",
            taken.program, env.origin
        )));
    }
    match taken.state {
        Carrying::Open | Carrying::Claimed { .. } => {
            ended(ctx, request, taken, Carrying::Cancelled)?;
        }
        _ => CARRIAGES.remove(ctx, &request),
    }
    Ok(())
}

pub(crate) fn left(ctx: &ExecCtx, before: &[Relay], after: &[Relay]) -> Result<(), Error> {
    let gone = before
        .iter()
        .filter(|halo| after.iter().all(|kept| kept.key != halo.key));
    for halo in gone {
        for (key, request) in CLAIMS.scan(ctx, CLAIMS.prefix_of(&halo.key))? {
            let taken = claimed_by(ctx, request, &key)?;
            let why = "the halo that claimed it speaks for this network no more".to_owned();
            ended(ctx, request, taken, Carrying::Failed { why })?;
        }
    }
    Ok(())
}

pub(super) fn index_asked(ctx: &ExecCtx) -> Result<(), Error> {
    if ASKED_WHOLE.get(ctx)?.is_some() {
        return Ok(());
    }
    let claimed = CLAIMS.all(ctx)?.into_iter().map(|(_, request)| request);
    for request in claimed.chain(UNCLAIMED.all(ctx)?) {
        let link = carriage(ctx, request)?.link;
        ASKED.insert(ctx, &(link, request));
    }
    ASKED_WHOLE.put(ctx, &());
    Ok(())
}

pub(super) fn closed(ctx: &ExecCtx, request: u64, name: &str) -> Result<(), Error> {
    let taken = carriage(ctx, request)?;
    let why = format!("link {} to {name} closed", taken.link);
    ended(ctx, request, taken, Carrying::Failed { why })
}

fn ended(ctx: &ExecCtx, request: u64, mut taken: Carriage, state: Carrying) -> Result<(), Error> {
    let outcome = match &state {
        Carrying::Open | Carrying::Claimed { .. } => return Ok(()),
        Carrying::Received => WorkEnd::done(format!("the blob asked for as {request} came")),
        Carrying::Failed { why } => WorkEnd::failed(why.clone()),
        Carrying::Cancelled => WorkEnd::withdrawn(format!("request {request} was cancelled")),
    };
    ends(ctx, &Work::Request(request), outcome)?;
    if let Carrying::Claimed { key } = &taken.state {
        CLAIMS.remove(ctx, &(key.clone(), request));
        WRITTEN_AT.remove(ctx, &CARRIAGES.key(&request));
    }
    UNCLAIMED.remove(ctx, &request);
    ASKED.remove(ctx, &(taken.link, request));
    taken.state = state.clone();
    CARRIAGES.put(ctx, &request, &taken);
    let Some(told) = taken.told else {
        return Ok(());
    };
    let carried = Carried {
        request,
        blob: taken.blob,
        state,
    };
    let op = [told, abi::encode(&carried)].concat();
    let news = ctx.emit_raw(taken.program, op, Wanted::Wanted);
    TELLING.put(ctx, &(news.program, news.seq), &request);
    Ok(())
}

pub(super) fn answered(
    ctx: &ExecCtx,
    news: &(ProgramId, u64),
    outcome: &Outcome,
) -> Result<(), Error> {
    let Some(request) = TELLING.get(ctx, news)? else {
        return Ok(());
    };
    TELLING.remove(ctx, news);
    let took_the_news = matches!(outcome, Outcome::Applied { .. });
    if took_the_news {
        CARRIAGES.remove(ctx, &request);
    }
    Ok(())
}
