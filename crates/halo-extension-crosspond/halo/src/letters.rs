//! One-way letters between linked networks' relays: each end writes what the other lacks, by the
//! row it last proved of where it stands, finishes and never waits for an answer; a letter that
//! arrives is landed as this node, and what it wants goes back as a letter of this end's own.
use abi::BLOCK_BYTES;
use abi::prove::{Asked, Found};
use abi::role::halo::{Lock, StreamId};
use crosspond::placed::{self, Answered};
use crosspond_contract::{
    Asking, Carriage, Carrying, Letters as Formats, Link, LinkId, Op, READS_CARDS, Relay,
    StandingRow, StateProof, Taken, Version, Way, carriage_key, closed_key, halos_key, meeting_key,
    reads_key, taken_key,
};
use program::awaiting::all;
use program::{Ctx, Error};

use crate::relay::{
    Run, Trusting, acks, answered, carried, catch_up, delivery, our_link, pictures, prove, reach,
    relays_of, rotated, stuck, undialable, unsent,
};
use crate::served::{UNLANDABLE, landable, names};
use crate::versions::{RECORDS, VERSIONS};
use crate::wire::{Letter, Meta, Stream, Wants};
use crate::{carried as speech, hosted};

pub(crate) async fn deliver(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    relays: &[Relay],
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    raise(ctx, &crosspond, link).await?;
    formats(ctx, &crosspond, link, peer, relays).await?;
    let theirs = placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken);
    let wants = wanted(ctx, link, theirs.as_ref()).await?;
    let recording = recording(ctx, &crosspond, link)?;
    let asks = !wants.is_empty() || recording.is_some();
    if !asks && !owing(ctx, link, theirs.as_ref())? {
        return Ok(());
    }
    let collects = undialable(&placed::halos(ctx, &crosspond)?);
    let version = chosen(ctx, link)?;
    let mut letters = owed(
        ctx,
        link,
        peer,
        ours,
        theirs.as_ref(),
        Answering::none(version),
    )
    .await?;
    if !wants.is_empty() {
        letters.told.push(Letter::Wants(wants));
    }
    letters.told.extend(recording);
    if letters.told.is_empty() {
        return Ok(());
    }
    let meta = Meta::Message {
        link: peer,
        collects,
        version,
    };
    let mut stream = reached(ctx, &meta, relays).await?;
    write(ctx, &stream, &version, &letters.told).await?;
    letters.said(ctx, link).await?;
    if !collects {
        return Ok(());
    }
    let took = take(ctx, &mut stream, link).await?;
    read_whole(ctx, link, took.reading).await
}

async fn read_whole(ctx: &Ctx, link: LinkId, reading: Reading) -> Result<(), Error> {
    let Reading {
        refused,
        sent,
        last,
    } = reading;
    let ended = match &last {
        Some(op) => hosted::land(ctx, op).await,
        None => Ok(()),
    };
    let mut why = refused;
    if why.is_none() {
        why = untaken(ctx, link, sent).await?;
    }
    if let (None, Some(op), Err(error)) = (&why, &last, ended) {
        why = Some(refusal(&variant(op), &error));
    }
    stuck(ctx, link, Way::Reading, why).await
}

async fn untaken(ctx: &Ctx, link: LinkId, sent: Vec<Op>) -> Result<Option<String>, Error> {
    for op in sent {
        if !fresh(ctx, link, &op)? {
            continue;
        }
        let landed = hosted::land(ctx, &op).await;
        if let (Err(error), true) = (landed, fresh(ctx, link, &op)?) {
            return Ok(Some(refusal(&variant(&op), &error)));
        }
    }
    Ok(None)
}

async fn reached(ctx: &Ctx, meta: &Meta, relays: &[Relay]) -> Result<Stream, Error> {
    reach(ctx, meta, relays)
        .await?
        .ok_or_else(|| program::wrong_state("the linked network names no relay to write to"))
}

async fn raise(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<(), Error> {
    let from = placed::stands(ctx, crosspond, link)?;
    let mine = placed::taken(ctx, crosspond, link)?;
    let raised = match (from, mine) {
        (Some(from), Some(mine)) => mine.at >= from,
        _ => false,
    };
    match raised {
        true => Ok(()),
        false => hosted::submit(ctx, &Op::Stand { link }).await,
    }
}

async fn formats(
    ctx: &Ctx,
    crosspond: &str,
    link: LinkId,
    peer: LinkId,
    relays: &[Relay],
) -> Result<(), Error> {
    let Some(newest) = VERSIONS.last().copied() else {
        return Ok(());
    };
    if placed::formats_told(ctx, crosspond, link)? == Some(newest) {
        return Ok(());
    }
    let meta = Meta::Versions {
        link: peer,
        known: VERSIONS.to_vec(),
    };
    let stream = reached(ctx, &meta, relays).await?;
    hosted::finish(ctx, stream.id).await?;
    hosted::submit(ctx, &Op::Told { link, newest }).await
}

pub(crate) async fn closing(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    relays: &[Relay],
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    if !placed::closed(ctx, &crosspond, link)? {
        return hosted::submit(ctx, &Op::End { link }).await;
    }
    if !placed::untold(ctx, &crosspond, link)? {
        return Ok(());
    }
    let version = chosen(ctx, link)?;
    if !tells_a_close(&version) {
        return Err(program::wrong_state(
            "the other end reads no letter that says a link closed: it is told once it says it does",
        ));
    }
    let letters = closed(ctx, link, peer).await?;
    if letters.is_empty() {
        return Ok(());
    }
    let told = Op::Written {
        link,
        reported: None,
    };
    hosted::submit(ctx, &told).await?;
    let meta = Meta::Message {
        link: peer,
        collects: false,
        version,
    };
    let stream = reached(ctx, &meta, relays).await?;
    write(ctx, &stream, &version, &letters).await
}

fn tells_a_close(version: &Version) -> bool {
    let proof = StateProof {
        location: 0,
        proof: Vec::new(),
    };
    let closed = Op::Closed {
        link: 0,
        height: 0,
        header: None,
        proof,
    };
    carries(version, &Letter::Land(Box::new(closed)))
}

async fn closed(ctx: &Ctx, link: LinkId, peer: LinkId) -> Result<Vec<Letter>, Error> {
    let row = Asked {
        key: closed_key(link),
        value: None,
        before: None,
    };
    let mut proof = prove(ctx, vec![row]).await?;
    let Some(Found::Written { proof: written, .. }) = proof.found.pop() else {
        return Ok(Vec::new());
    };
    let theirs = placed::reported(ctx, &hosted::crosspond(ctx)?, link)?.map(|(_, taken)| taken);
    let held = theirs.as_ref().and_then(|taken| taken.header);
    let closed = Op::Closed {
        link: peer,
        height: proof.height,
        header: carried(held, proof.height, proof.header),
        proof: written,
    };
    let mut letters = trusted(ctx, peer, theirs.as_ref(), std::slice::from_ref(&closed)).await?;
    letters.push(Letter::Land(Box::new(closed)));
    Ok(letters)
}

fn recording(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<Option<Letter>, Error> {
    let wanted = placed::recording(ctx, crosspond, link)?;
    if wanted.is_empty() {
        return Ok(None);
    }
    let Some(version) = chosen_of(placed::letters(ctx, crosspond, link)?.as_ref()) else {
        return Ok(None);
    };
    let letter = Letter::Records(wanted);
    Ok(carries(&version, &letter).then_some(letter))
}

pub fn carries(version: &Version, letter: &Letter) -> bool {
    let Some(at) = VERSIONS.iter().position(|known| known == version) else {
        return false;
    };
    let Some(record) = RECORDS.get(at) else {
        return false;
    };
    protocol::written(record, &abi::encode(letter)).is_ok()
}

fn owing(ctx: &Ctx, link: LinkId, theirs: Option<&Taken>) -> Result<bool, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mine = placed::taken(ctx, &crosspond, link)?;
    let written = placed::written(ctx, &crosspond, link)?;
    if mine
        .as_ref()
        .is_some_and(|mine| reports(theirs, mine, written))
    {
        return Ok(true);
    }
    let Some(taken) = theirs else {
        return Ok(false);
    };
    if !unsent(ctx, link, taken.next_in)?.is_empty() {
        return Ok(true);
    }
    if !still(&answered(ctx, link)?, taken).is_empty() {
        return Ok(true);
    }
    for role in placed::spoken_roles(ctx, &crosspond)? {
        let versions = placed::spoken(ctx, &crosspond, &role)?.unwrap_or_default();
        if versions != placed::said(ctx, &crosspond, link, &role)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn received(
    ctx: &Ctx,
    stream: StreamId,
    from: &[u8],
    link: LinkId,
    collects: bool,
    version: Version,
) -> Result<(), Error> {
    let message = Message {
        stream: Stream::new(stream),
        link,
        collects,
        version,
    };
    if !names(ctx, link, from)? {
        return moved(ctx, message, from).await;
    }
    taking(ctx, message, from).await
}

pub(crate) struct Message {
    pub(crate) stream: Stream,
    pub(crate) link: LinkId,
    pub(crate) collects: bool,
    pub(crate) version: Version,
}

async fn moved(ctx: &Ctx, mut message: Message, from: &[u8]) -> Result<(), Error> {
    let link = message.link;
    let name = [format!("moved/{link}/").as_bytes(), from].concat();
    let readable = VERSIONS.contains(&message.version);
    if !readable || hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return hosted::finish(ctx, message.stream.id).await;
    }
    let named = introduced(ctx, &mut message.stream, link, from).await;
    hosted::unlock(ctx, name).await?;
    let Ok(Some(proven)) = named else {
        return hosted::finish(ctx, message.stream.id).await;
    };
    for op in proven {
        hosted::submit(ctx, &op).await?;
    }
    taking(ctx, message, from).await
}

async fn introduced(
    ctx: &Ctx,
    stream: &mut Stream,
    link: LinkId,
    from: &[u8],
) -> Result<Option<Vec<Op>>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let most = usize::try_from(crosspond_contract::MAX_PAGE).unwrap_or(usize::MAX);
    let mut headers = Vec::new();
    while let Some(Letter::Land(op)) = stream.next::<Letter>(ctx).await? {
        match *op {
            Op::Header { link: to, header } if to == link && headers.len() < most => {
                headers.push(header);
            }
            op @ Op::Stands { .. } if landable(&op, link) => {
                let halos = placed::moved(ctx, &crosspond, link, &headers, &op)?;
                if halos.iter().all(|halo| halo.key != from) {
                    return Ok(None);
                }
                let mut proven: Vec<Op> = headers
                    .into_iter()
                    .map(|header| Op::Header { link, header })
                    .collect();
                proven.push(op);
                return Ok(Some(proven));
            }
            _ => return Ok(None),
        }
    }
    Ok(None)
}

pub fn chosen_of(known: Option<&Formats>) -> Option<Version> {
    let Some(letters) = known else {
        return VERSIONS.last().copied();
    };
    VERSIONS
        .iter()
        .rev()
        .find(|ours| letters.known.contains(ours))
        .copied()
}

fn chosen(ctx: &Ctx, link: LinkId) -> Result<Version, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let known = placed::letters(ctx, &crosspond, link)?;
    chosen_of(known.as_ref()).ok_or_else(|| {
        let theirs = known.map(|letters| letters.known).unwrap_or_default();
        program::wrong_state(format!(
            "no letter format in common: the other end knows {theirs:02x?}"
        ))
    })
}

fn newest_read(ctx: &Ctx, link: LinkId, shown: Version) -> Result<Version, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut known = placed::letters(ctx, &crosspond, link)?;
    if let Some(letters) = known.as_mut() {
        letters.known.push(shown);
    }
    Ok(chosen_of(known.as_ref()).unwrap_or(shown))
}

async fn know(ctx: &Ctx, link: LinkId, known: Vec<Version>) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let row = placed::letters(ctx, &crosspond, link)?;
    let mut letters = Formats { known, met: None };
    letters.met = chosen_of(Some(&letters));
    if row.as_ref() == Some(&letters) {
        return Ok(());
    }
    let Formats { known, met } = letters;
    hosted::submit(ctx, &Op::Letters { link, known, met }).await
}

async fn learned(ctx: &Ctx, link: LinkId, version: Version) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let row = placed::letters(ctx, &crosspond, link)?;
    let mut known = row.map(|letters| letters.known).unwrap_or_default();
    if known.contains(&version) {
        return Ok(());
    }
    known.push(version);
    know(ctx, link, known).await
}

pub(crate) async fn versions(
    ctx: &Ctx,
    stream: StreamId,
    from: &[u8],
    link: LinkId,
    known: Vec<Version>,
) -> Result<(), Error> {
    hosted::finish(ctx, stream).await?;
    if !names(ctx, link, from)? {
        return Ok(());
    }
    know(ctx, link, known).await
}

async fn unknown(ctx: &Ctx, stream: StreamId, link: LinkId) -> Result<(), Error> {
    hosted::finish(ctx, stream).await?;
    let Some(peer) = our_link(ctx, link)?.peer else {
        return Ok(());
    };
    let meta = Meta::Versions {
        link: peer,
        known: VERSIONS.to_vec(),
    };
    match reach(ctx, &meta, &relays_of(ctx, link)?).await? {
        Some(back) => hosted::finish(ctx, back.id).await,
        None => Ok(()),
    }
}

pub(crate) async fn taking(ctx: &Ctx, message: Message, from: &[u8]) -> Result<(), Error> {
    let link = message.link;
    let name = format!("served/{link}").into_bytes();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return hosted::finish(ctx, message.stream.id).await;
    }
    if !VERSIONS.contains(&message.version) {
        let answered = unknown(ctx, message.stream.id, link).await;
        hosted::unlock(ctx, name).await?;
        return answered;
    }
    if our_link(ctx, link)?.closed {
        let answered = tell_closed(ctx, message).await;
        hosted::unlock(ctx, name).await?;
        return answered;
    }
    let mut message = message;
    let mut took = take(ctx, &mut message.stream, link).await?;
    let reading = std::mem::take(&mut took.reading);
    let answering = async {
        let answered = answer(ctx, message, from, took).await;
        hosted::unlock(ctx, name).await?;
        answered
    };
    let both: [Run; 2] = [
        Box::pin(answering),
        Box::pin(read_whole(ctx, link, reading)),
    ];
    all(both).await.into_iter().collect()
}

async fn tell_closed(ctx: &Ctx, mut message: Message) -> Result<(), Error> {
    let Some(peer) = our_link(ctx, message.link)?.peer else {
        return hosted::finish(ctx, message.stream.id).await;
    };
    while let Some(letter) = message.stream.next::<Letter>(ctx).await? {
        let closed_there = matches!(&letter, Letter::Land(op) if matches!(**op, Op::Closed { .. }));
        if closed_there {
            return hosted::finish(ctx, message.stream.id).await;
        }
    }
    if !message.collects {
        message.version = newest_read(ctx, message.link, message.version)?;
    }
    if !tells_a_close(&message.version) {
        return hosted::finish(ctx, message.stream.id).await;
    }
    let letters = closed(ctx, message.link, peer).await?;
    respond(ctx, message, peer, &letters).await
}

async fn respond(
    ctx: &Ctx,
    message: Message,
    peer: LinkId,
    letters: &[Letter],
) -> Result<(), Error> {
    let Message {
        stream,
        link,
        collects,
        version,
    } = message;
    if letters.is_empty() {
        return hosted::finish(ctx, stream.id).await;
    }
    if collects {
        return write(ctx, &stream, &version, letters).await;
    }
    hosted::finish(ctx, stream.id).await?;
    let meta = Meta::Message {
        link: peer,
        collects: false,
        version,
    };
    let back = reached(ctx, &meta, &relays_of(ctx, link)?).await?;
    write(ctx, &back, &version, letters).await
}

async fn answer(ctx: &Ctx, mut message: Message, from: &[u8], took: Took) -> Result<(), Error> {
    let link = message.link;
    let Took {
        theirs,
        wants,
        records,
        ..
    } = took;
    let ours = our_link(ctx, link)?;
    let peer = ours.peer.filter(|_| !ours.closed);
    let Some(peer) = peer else {
        return hosted::finish(ctx, message.stream.id).await;
    };
    learned(ctx, link, message.version).await?;
    let crosspond = hosted::crosspond(ctx)?;
    let theirs = match theirs {
        Some(taken) => Some(taken),
        None => placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken),
    };
    if !message.collects {
        message.version = chosen(ctx, link)?;
    }
    let answering = Answering {
        version: message.version,
        wants: &wants,
        records: &records,
        owes: message.collects,
    };
    let mut letters = owed(ctx, link, peer, &ours, theirs.as_ref(), answering).await?;
    letters.told.extend(serve(ctx, link, from, &wants).await?);
    respond(ctx, message, peer, &letters.told).await?;
    letters.said(ctx, link).await
}

async fn write(
    ctx: &Ctx,
    stream: &Stream,
    version: &Version,
    letters: &[Letter],
) -> Result<(), Error> {
    for letter in letters.iter().filter(|letter| carries(version, letter)) {
        stream.send(ctx, letter).await?;
    }
    hosted::finish(ctx, stream.id).await
}

struct Letters {
    told: Vec<Letter>,
    spoken: Vec<(String, Vec<crosspond_contract::Version>)>,
    written: Option<Option<u64>>,
}

impl Letters {
    async fn said(self, ctx: &Ctx, link: LinkId) -> Result<(), Error> {
        if let Some(reported) = self.written {
            hosted::submit(ctx, &Op::Written { link, reported }).await?;
        }
        for (role, versions) in self.spoken {
            hosted::submit(
                ctx,
                &Op::Said {
                    link,
                    role,
                    versions,
                },
            )
            .await?;
        }
        Ok(())
    }
}

async fn stands(ctx: &Ctx, peer: LinkId, held: Option<u64>) -> Result<Option<Op>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut rows = Vec::new();
    if let Some(level) = placed::reads(ctx, &crosspond)? {
        rows.push(asked(reads_key(), abi::encode(&level)));
    }
    if let Some(meeting) = placed::meeting(ctx, &crosspond)? {
        rows.push(asked(meeting_key(), abi::encode(&meeting)));
    }
    let halos = placed::halos(ctx, &crosspond)?;
    if !halos.is_empty() {
        rows.push(asked(halos_key(), abi::encode(&halos)));
    }
    let keys: Vec<Vec<u8>> = rows.iter().map(|row| row.key.clone()).collect();
    let proof = prove(ctx, rows).await?;
    let mut standing = Vec::new();
    for (key, found) in keys.iter().zip(proof.found) {
        let Found::Written {
            value,
            proof: written,
        } = found
        else {
            return Ok(None);
        };
        standing.push(standing_of(key, &value, written)?);
    }
    Ok(Some(Op::Stands {
        link: peer,
        height: proof.height,
        header: carried(held, proof.height, proof.header),
        rows: standing,
    }))
}

fn standing_of(key: &[u8], value: &[u8], proof: StateProof) -> Result<StandingRow, Error> {
    let error = program::kernel::error_from;
    if key == reads_key() {
        let level = abi::decode(value).map_err(error)?;
        return Ok(StandingRow::Reads { level, proof });
    }
    if key == meeting_key() {
        let meeting = abi::decode(value).map_err(error)?;
        return Ok(StandingRow::Meeting { meeting, proof });
    }
    let halos = abi::decode(value).map_err(error)?;
    Ok(StandingRow::Halos { halos, proof })
}

struct Answering<'a> {
    version: Version,
    wants: &'a Wants,
    records: &'a [(String, Version)],
    owes: bool,
}

static UNASKED: Wants = Wants {
    pictures: Vec::new(),
    hearing: Vec::new(),
    carriages: Vec::new(),
};

impl Answering<'static> {
    fn none(version: Version) -> Answering<'static> {
        Answering {
            version,
            wants: &UNASKED,
            records: &[],
            owes: true,
        }
    }
}

struct Standing {
    first: Option<Op>,
    last: Op,
    written: Option<u64>,
}

async fn standing(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    theirs: Option<&Taken>,
    version: &Version,
) -> Result<Option<Standing>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let Some(mine) = placed::taken(ctx, &crosspond, link)? else {
        return Ok(None);
    };
    if !reports(theirs, &mine, placed::written(ctx, &crosspond, link)?) {
        return Ok(None);
    }
    let held = theirs.and_then(|taken| taken.header);
    let Some((op, proven)) = reported(ctx, link, peer, held).await? else {
        return Ok(None);
    };
    if !reports(theirs, &proven, placed::written(ctx, &crosspond, link)?) {
        return Ok(None);
    }
    let from = placed::stands(ctx, &crosspond, link)?;
    if !told_anew(theirs, from) {
        return Ok(Some(Standing {
            first: None,
            last: op,
            written: proven.reported,
        }));
    }
    let Some(stands) = stands(ctx, peer, held).await? else {
        return Ok(None);
    };
    let told = Letter::Land(Box::new(stands.clone()));
    Ok(Some(Standing {
        first: carries(version, &told).then_some(stands),
        last: op,
        written: proven.reported,
    }))
}

pub fn told_anew(theirs: Option<&Taken>, from: Option<u64>) -> bool {
    theirs.is_none_or(|taken| taken.reported < from)
}

async fn trusted(
    ctx: &Ctx,
    peer: LinkId,
    theirs: Option<&Taken>,
    due: &[Op],
) -> Result<Vec<Letter>, Error> {
    let Some(taken) = theirs else {
        return Ok(Vec::new());
    };
    let mut trusting = Trusting::reported(taken);
    if !due.iter().any(|op| rotated(op, &trusting)) {
        return Ok(Vec::new());
    }
    let mut headers: Vec<Letter> = Vec::new();
    let page = async |_: &mut Vec<Letter>, after: Option<u64>| hosted::changes(ctx, after).await;
    let header = async |headers: &mut Vec<Letter>, header| {
        let op = Op::Header { link: peer, header };
        headers.push(Letter::Land(Box::new(op)));
        Ok(())
    };
    catch_up(&mut headers, &mut trusting, page, header).await?;
    Ok(headers)
}

async fn owed(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    theirs: Option<&Taken>,
    answering: Answering<'_>,
) -> Result<Letters, Error> {
    let Answering {
        version,
        wants,
        records,
        owes,
    } = answering;
    let crosspond = hosted::crosspond(ctx)?;
    let held = theirs.and_then(|taken| taken.header);
    let mut due = Vec::new();
    let mut standing = match owes {
        true => standing(ctx, link, peer, theirs, &version).await?,
        false => None,
    };
    let written = standing.as_ref().map(|standing| standing.written);
    due.extend(standing.as_mut().and_then(|standing| standing.first.take()));
    let mut spoken = Vec::new();
    if let Some(taken) = theirs {
        let reads_cards =
            placed::peer_reads(ctx, &crosspond, link)?.is_some_and(|level| level >= READS_CARDS);
        if owes {
            let unsent = unsent(ctx, link, taken.next_in)?;
            due.extend(delivery(ctx, link, peer, ours, held, unsent, reads_cards).await?);
            let still = still(&answered(ctx, link)?, taken);
            due.extend(acks(ctx, link, peer, ours, held, still).await?);
        }
        for role in placed::spoken_roles(ctx, &crosspond)? {
            let versions = placed::spoken(ctx, &crosspond, &role)?.unwrap_or_default();
            let asked_for = wants.hearing.contains(&role);
            let untold = owes && versions != placed::said(ctx, &crosspond, link, &role)?;
            if !asked_for && !untold {
                continue;
            }
            if let Some(op) = heard(ctx, peer, held, &role).await? {
                spoken.push((role, versions));
                due.push(op);
            }
        }
        if !wants.pictures.is_empty() {
            due.extend(pictures(ctx, &ours.name, peer, wants.pictures.clone()).await?);
        }
    }
    due.extend(standing.map(|standing| standing.last));
    let mut told = trusted(ctx, peer, theirs, &due).await?;
    let mut after = Vec::new();
    if !wants.hearing.is_empty() {
        let kept = placed::spoken_roles(ctx, &crosspond)?;
        after.extend(speaks_none(&wants.hearing, &kept));
    }
    for (role, version) in records {
        match speech::record(ctx, &crosspond, role, *version).await? {
            Some(record) => due.push(Op::Recorded {
                link: peer,
                version: *version,
                record,
            }),
            None => after.push(Letter::Unrecorded { version: *version }),
        }
    }
    told.extend(due.into_iter().map(|op| Letter::Land(Box::new(op))));
    told.extend(after);
    Ok(Letters {
        told,
        spoken,
        written,
    })
}

pub fn speaks_none(asked: &[String], kept: &[String]) -> Vec<Letter> {
    asked
        .iter()
        .filter(|role| !kept.contains(*role))
        .map(|role| Letter::Unspoken { role: role.clone() })
        .collect()
}

pub fn behind(theirs: Option<&Taken>, mine: &Taken) -> bool {
    theirs.is_none_or(|taken| taken.reported < Some(mine.at))
}

pub fn reports(theirs: Option<&Taken>, mine: &Taken, written: Option<Option<u64>>) -> bool {
    behind(theirs, mine) || written != Some(mine.reported)
}

pub fn still(answered: &[Answered], theirs: &Taken) -> Vec<u64> {
    let lacks_the_lowest = answered.iter().any(|ack| ack.seq == theirs.low_out);
    let unheard = |ack: &&Answered| {
        let after_its_last_word = ack.at.is_none_or(|at| theirs.reported < Some(at));
        ack.seq >= theirs.low_out && (lacks_the_lowest || after_its_last_word)
    };
    answered.iter().filter(unheard).map(|ack| ack.seq).collect()
}

async fn reported(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    held: Option<u64>,
) -> Result<Option<(Op, Taken)>, Error> {
    let row = Asked {
        key: taken_key(link),
        value: None,
        before: None,
    };
    let mut proof = prove(ctx, vec![row]).await?;
    let Some(Found::Written {
        value,
        proof: written,
    }) = proof.found.pop()
    else {
        return Ok(None);
    };
    let taken: Taken = abi::decode(&value).map_err(program::kernel::error_from)?;
    let op = Op::Reported {
        link: peer,
        height: proof.height,
        header: carried(held, proof.height, proof.header),
        taken: taken.clone(),
        proof: written,
    };
    Ok(Some((op, taken)))
}

async fn heard(
    ctx: &Ctx,
    peer: LinkId,
    held: Option<u64>,
    role: &str,
) -> Result<Option<Op>, Error> {
    let crate::wire::Told::Spoken(Some(speech)) = speech::spoken(ctx, role).await? else {
        return Ok(None);
    };
    let crate::wire::Speech {
        height,
        header,
        versions,
        proof,
    } = *speech;
    Ok(Some(Op::Heard {
        link: peer,
        role: role.to_owned(),
        versions,
        height,
        header: carried(held, height, header),
        proof,
    }))
}

pub(crate) async fn wanted(
    ctx: &Ctx,
    link: LinkId,
    theirs: Option<&Taken>,
) -> Result<Wants, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut wants = Wants::default();
    let reads_cards =
        placed::peer_reads(ctx, &crosspond, link)?.is_some_and(|level| level >= READS_CARDS);
    if reads_cards {
        (wants.pictures, _) = placed::waiting(ctx, &crosspond, link, None)?;
    }
    wants.hearing = placed::hearing(ctx, &crosspond, link)?;
    let key = hosted::placement(ctx).await?.node;
    let held = theirs.and_then(|taken| taken.header);
    for request in placed::claims(ctx, &crosspond, &key)? {
        let Some(carriage) = placed::carriage(ctx, &crosspond, request)? else {
            continue;
        };
        if carriage.link != link {
            continue;
        }
        if hosted::holds(ctx, &carriage).await? {
            continue;
        }
        let name = format!("carriage/{request}").into_bytes();
        if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
            continue;
        }
        hosted::unlock(ctx, name).await?;
        let mut proof = prove(
            ctx,
            vec![asked(carriage_key(request), abi::encode(&carriage))],
        )
        .await?;
        let Some(Found::Written { proof: written, .. }) = proof.found.pop() else {
            continue;
        };
        wants.carriages.push(Asking {
            request,
            carriage,
            height: proof.height,
            header: carried(held, proof.height, proof.header),
            proof: written,
        });
    }
    Ok(wants)
}

async fn serve(ctx: &Ctx, link: LinkId, from: &[u8], wants: &Wants) -> Result<Vec<Letter>, Error> {
    let mut letters = Vec::new();
    for asking in &wants.carriages {
        let request = asking.request;
        let Some(held) = ctx.blob_get(asking.carriage.blob) else {
            letters.push(Letter::Unserved {
                request,
                why: format!("this node holds no {:?} to serve", asking.carriage.blob),
            });
            continue;
        };
        let op = Op::Serve {
            link,
            fetcher: from.to_vec(),
            asking: asking.clone(),
        };
        if let Err(refused) = hosted::land(ctx, &op).await {
            letters.push(Letter::Unserved {
                request,
                why: refused.message,
            });
            continue;
        }
        letters.push(Letter::Blob {
            request,
            kind: held.kind.clone(),
            len: held.body.len() as u64,
        });
        letters.extend(
            held.body
                .chunks(part_bytes())
                .map(|part| Letter::Part(part.to_vec())),
        );
    }
    Ok(letters)
}

pub fn part_bytes() -> usize {
    BLOCK_BYTES - abi::encode(&Letter::Part(Vec::new())).len()
}

#[derive(Default)]
struct Took {
    theirs: Option<Taken>,
    wants: Wants,
    records: Vec<(String, Version)>,
    reading: Reading,
}

#[derive(Default)]
struct Reading {
    refused: Option<String>,
    sent: Vec<Op>,
    last: Option<Op>,
}

impl Took {
    fn ran(&mut self, what: &str, ran: Result<(), Error>) {
        if let Err(error) = ran {
            self.reading.refused.get_or_insert(refusal(what, &error));
        }
    }

    async fn land(&mut self, ctx: &Ctx, link: LinkId, op: Op) -> Result<(), Error> {
        let Some(op) = land_new(ctx, link, op)? else {
            return Ok(());
        };
        let Some(before) = self.reading.last.replace(op) else {
            return Ok(());
        };
        hosted::submit(ctx, &before).await?;
        self.reading.sent.push(before);
        Ok(())
    }
}

fn refusal(what: &str, error: &Error) -> String {
    format!("{what} refused as {}: {}", error.code, error.message)
}

async fn take(ctx: &Ctx, stream: &mut Stream, link: LinkId) -> Result<Took, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut took = Took::default();
    let mut bringing: Option<Bringing> = None;
    loop {
        let letter = match stream.next::<Letter>(ctx).await {
            Ok(Some(letter)) => letter,
            Ok(None) => break,
            Err(error) => {
                took.ran("the rest of a letter", Err(error));
                if let Some(cut) = bringing.take() {
                    cut.leave(ctx).await?;
                }
                break;
            }
        };
        match letter {
            Letter::Land(op) => {
                if let Op::Reported { taken, .. } = op.as_ref() {
                    took.theirs = Some(taken.clone());
                }
                let what = variant(&op);
                let landed = took.land(ctx, link, *op).await;
                took.ran(&what, landed);
            }
            Letter::Wants(asked) => took.wants = asked,
            Letter::Unspoken { role } => {
                if placed::waits_to_hear(ctx, &crosspond, link, &role)? {
                    let landed = hosted::submit(ctx, &Op::Unspoken { link, role }).await;
                    took.ran("Unspoken", landed);
                }
            }
            Letter::Records(wanted) => took.records = wanted,
            Letter::Unrecorded { version } => {
                if placed::waits_for_record(ctx, &crosspond, link, version)? {
                    let landed = hosted::submit(ctx, &Op::Unrecorded { link, version }).await;
                    took.ran("Unrecorded", landed);
                }
            }
            Letter::Unserved { request, why } => {
                let landed = ended(ctx, request, Op::Failed { request, why }).await;
                took.ran("Unserved", landed);
            }
            Letter::Blob { request, kind, .. } => {
                if let Some(done) = bringing.take() {
                    let landed = done.end(ctx).await;
                    took.ran("Blob", landed);
                }
                bringing = Bringing::start(ctx, request, kind).await?;
            }
            Letter::Part(part) => {
                if let Some(brought) = bringing.as_mut() {
                    brought.part(&part);
                }
            }
        }
    }
    if let Some(done) = bringing {
        let landed = done.end(ctx).await;
        took.ran("Blob", landed);
    }
    took.records
        .truncate(usize::try_from(crosspond_contract::MAX_PAGE).unwrap_or(usize::MAX));
    Ok(took)
}

fn variant(op: &Op) -> String {
    let written = format!("{op:?}");
    let named = written.split([' ', '{', '(']).next();
    named.unwrap_or_default().to_owned()
}

async fn ended(ctx: &Ctx, request: u64, end: Op) -> Result<(), Error> {
    let claimed = placed::carriage(ctx, &hosted::crosspond(ctx)?, request)?
        .is_some_and(|carriage| matches!(carriage.state, Carrying::Claimed { .. }));
    match claimed {
        true => hosted::submit(ctx, &end).await,
        false => Ok(()),
    }
}

pub fn fits(held: usize, part: usize, asked: u64) -> bool {
    u64::try_from(held.saturating_add(part)).is_ok_and(|brought| brought <= asked)
}

struct Bringing {
    request: u64,
    kind: String,
    carriage: Carriage,
    body: Vec<u8>,
    over: bool,
}

impl Bringing {
    async fn start(ctx: &Ctx, request: u64, kind: String) -> Result<Option<Bringing>, Error> {
        let crosspond = hosted::crosspond(ctx)?;
        let Some(carriage) = placed::carriage(ctx, &crosspond, request)? else {
            return Ok(None);
        };
        let name = format!("carriage/{request}").into_bytes();
        if hosted::lock(ctx, name).await? == Lock::Busy {
            return Ok(None);
        }
        Ok(Some(Bringing {
            request,
            kind,
            carriage,
            body: Vec::new(),
            over: false,
        }))
    }

    fn part(&mut self, part: &[u8]) {
        if self.over || !fits(self.body.len(), part.len(), self.carriage.len) {
            self.over = true;
            self.body = Vec::new();
            return;
        }
        self.body.extend_from_slice(part);
    }

    async fn leave(&self, ctx: &Ctx) -> Result<(), Error> {
        hosted::unlock(ctx, format!("carriage/{}", self.request).into_bytes()).await
    }

    async fn end(self, ctx: &Ctx) -> Result<(), Error> {
        let ended = self.ended(ctx).await;
        self.leave(ctx).await?;
        self::ended(ctx, self.request, ended).await
    }

    async fn ended(&self, ctx: &Ctx) -> Op {
        let request = self.request;
        let failed = |why: String| Op::Failed { request, why };
        let len = self.carriage.len;
        if self.over {
            return failed(format!(
                "the relay's letter passed the {len} bytes the carriage asks"
            ));
        }
        if self.body.len() as u64 != len {
            return failed(format!(
                "the relay's letter ended at {} of {len} bytes",
                self.body.len()
            ));
        }
        match hosted::put(ctx, self.kind.clone(), self.body.clone()).await {
            Ok(put) if put.first() == Some(&self.carriage.blob) => Op::Received { request },
            Ok(_) => failed("the relay served bytes of another blob".to_owned()),
            Err(error) => failed(error.message),
        }
    }
}

fn land_new(ctx: &Ctx, link: LinkId, op: Op) -> Result<Option<Op>, Error> {
    if !landable(&op, link) {
        return Err(program::unauthorized(UNLANDABLE));
    }
    let op = match op {
        Op::DeliverPictures { mut pictures, .. } => {
            let crosspond = hosted::crosspond(ctx)?;
            let mut waited = Vec::new();
            for picture in &pictures {
                waited.push(placed::waits_for_picture(
                    ctx,
                    &crosspond,
                    link,
                    picture.account,
                )?);
            }
            let mut waited = waited.into_iter();
            pictures.retain(|_| waited.next().unwrap_or(false));
            Op::DeliverPictures { link, pictures }
        }
        other => other,
    };
    Ok(fresh(ctx, link, &op)?.then_some(op))
}

fn fresh(ctx: &Ctx, link: LinkId, op: &Op) -> Result<bool, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let ours = our_link(ctx, link)?;
    Ok(match op {
        Op::Header { header, .. } => {
            let height = placed::proven_height(header)?;
            ours.header.is_none_or(|held| held < height)
        }
        Op::DeliverProven { packets, .. } => packets
            .iter()
            .any(|proven| proven.packet.seq >= ours.next_in),
        Op::DeliverCarded { packets, .. } => packets
            .iter()
            .any(|carded| carded.proven.packet.seq >= ours.next_in),
        Op::Reported { height, .. } => {
            placed::reported(ctx, &crosspond, link)?.is_none_or(|(kept, _)| kept < *height)
        }
        Op::PeerReads { level, .. } => {
            placed::peer_reads(ctx, &crosspond, link)?.is_none_or(|kept| kept < *level)
        }
        Op::Meets { meeting, .. } => placed::meets(ctx, &crosspond, link)?
            .is_none_or(|kept| kept.sequence < meeting.sequence),
        Op::Heard { role, versions, .. } => {
            placed::heard(ctx, &crosspond, link, role)?.as_ref() != Some(versions)
                || placed::waits_to_hear(ctx, &crosspond, link, role)?
        }
        Op::DeliverPictures { pictures, .. } => {
            let mut waited = false;
            for picture in pictures {
                waited |= placed::waits_for_picture(ctx, &crosspond, link, picture.account)?;
            }
            waited
        }
        Op::Acked { acked, .. } => {
            let mut owed = false;
            for ack in &acked.acks {
                owed |= placed::owes(ctx, &crosspond, link, ack.settled.seq)?;
            }
            owed
        }
        Op::Recorded { version, .. } => placed::waits_for_record(ctx, &crosspond, link, *version)?,
        Op::Stands { height, rows, .. } => {
            let mut news = false;
            for row in rows {
                news |= match row {
                    StandingRow::Reads { level, .. } => {
                        placed::peer_reads(ctx, &crosspond, link)?.is_none_or(|kept| kept < *level)
                    }
                    StandingRow::Meeting { meeting, .. } => placed::meets(ctx, &crosspond, link)?
                        .is_none_or(|kept| kept.sequence < meeting.sequence),
                    StandingRow::Halos { halos, .. } => {
                        placed::relays_news(ctx, &crosspond, link, *height, halos)?
                    }
                };
            }
            news
        }
        Op::Closed { .. } => !ours.closed,
        _ => true,
    })
}

fn asked(key: Vec<u8>, value: Vec<u8>) -> Asked {
    Asked {
        key,
        value: Some(value),
        before: None,
    }
}
