//! One-way letters between linked networks' relays: each end writes what the other lacks, by the
//! row it last proved of where it stands, and finishes; a letter that arrives is landed as this
//! node, and what it wants goes back as a letter of this end's own.
use abi::BLOCK_BYTES;
use abi::prove::Found;
use abi::role::halo::{Lock, StreamId};
use crosspond::placed;
use crosspond_contract::{
    Carriage, Carrying, Letters as Formats, Link, LinkId, Op, Relay, StandingRow, StateProof,
    Taken, Version, Way, closed_key,
};
use program::awaiting::all;
use program::{Ctx, Error};

use crate::owed::{Letters, Owed, heard, stands, told_anew, wanted};
use crate::relay::{
    Row, Run, Trusting, Went, carried, catch_up, our_link, pictures, prove, reach, relays_of,
    rotated, stuck, undialable,
};
use crate::served::{UNLANDABLE, landable, names};
use crate::versions::{RECORDS, VERSIONS};
use crate::wire::{Letter, Meta, Stream, Wants};
use crate::{carried as speech, hosted, wire};

pub(crate) async fn deliver(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    relays: &[Relay],
) -> Result<Went, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    if reads_more(ctx, &crosspond, link).await? {
        return Ok(Went::Nowhere);
    }
    if stands_anew(ctx, &crosspond, link).await? {
        return Ok(Went::Nowhere);
    }
    let version = chosen(ctx, link)?;
    let theirs = placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken);
    let mut owed = Owed::of(ctx, link, theirs.as_ref(), &version)?;
    owed.wanted = wanted(ctx, link).await?;
    owed.records = recording(ctx, &crosspond, link, &version)?;
    if owed.is_empty() {
        return Ok(Went::Through);
    }
    if owed.told_already(ctx, &crosspond, link)? {
        return Ok(Went::Nowhere);
    }
    let mut letters = owed.proven(ctx, link, peer, ours).await?;
    if letters.nothing_new(ctx, &crosspond, link)? {
        return Ok(Went::Nowhere);
    }
    let from = placed::stands(ctx, &crosspond, link)?;
    let lacks_ours = told_anew(theirs.as_ref(), from) || !newer(&version).is_empty();
    let names_ours = letters.stands() && lacks_ours;
    if names_ours {
        name_ours(ctx, link).await?;
    }
    let told = letters.told(ctx, peer, theirs.as_ref()).await?;
    let collects = undialable(&placed::halos(ctx, &crosspond)?);
    let opening = Opening {
        link: peer,
        collects,
        version,
        takes_letters: opens_with_letters(ctx, link, &version)?,
    };
    let mut posted = Posted::open(ctx, opening, relays, &told).await?;
    posted.finish(ctx).await?;
    letters.wrote(ctx, link).await?;
    if collects {
        collected(ctx, link, &mut posted.stream).await?;
    }
    Ok(Went::Through)
}

async fn collected(ctx: &Ctx, link: LinkId, stream: &mut Stream) -> Result<(), Error> {
    let mut hold = Hold::on(format!("collected/{link}"));
    let took = take(ctx, stream, link, &mut hold).await?;
    hold.leave(ctx).await?;
    read_whole(ctx, link, took.reading).await
}

async fn reads_more(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<bool, Error> {
    let Some(newest) = VERSIONS.last().copied() else {
        return Ok(false);
    };
    if placed::formats_told(ctx, crosspond, link)? == Some(newest) {
        return Ok(false);
    }
    hosted::submit(ctx, &Op::Told { link, newest }).await?;
    Ok(true)
}

async fn stands_anew(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<bool, Error> {
    let from = placed::told_from(ctx, crosspond, link)?;
    let mine = placed::taken(ctx, crosspond, link)?;
    let raised = match (from, &mine) {
        (Some(from), Some(mine)) => mine.at >= from,
        _ => false,
    };
    let unheard = match &mine {
        Some(mine) => placed::unheard(ctx, crosspond, link, mine)?,
        None => false,
    };
    let owes_a_stand = !raised || unheard;
    if owes_a_stand {
        hosted::submit(ctx, &Op::Stand { link }).await?;
    }
    Ok(unheard)
}

async fn read_whole(ctx: &Ctx, link: LinkId, reading: Reading) -> Result<(), Error> {
    let Reading {
        refused,
        sent,
        last,
    } = reading;
    let mut hold = Hold::on(format!("judging/{link}"));
    if !hold.take(ctx).await? {
        if let Some(op) = &last {
            hosted::submit(ctx, op).await?;
        }
        return match refused {
            Some(why) => stuck(ctx, link, Way::Reading, Some(why)).await,
            None => Ok(()),
        };
    }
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
    stuck(ctx, link, Way::Reading, why).await?;
    hold.leave(ctx).await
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

pub(crate) async fn closing(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    relays: &[Relay],
) -> Result<Went, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    if !placed::closed(ctx, &crosspond, link)? {
        hosted::submit(ctx, &Op::End { link }).await?;
        return Ok(Went::Nowhere);
    }
    if !placed::untold(ctx, &crosspond, link)? {
        return Ok(Went::Through);
    }
    let version = chosen(ctx, link)?;
    if !tells_a_close(&version) {
        return Err(program::wrong_state(
            "the other end reads no letter that says a link closed: it is told once it says it does",
        ));
    }
    let letter = ctx.sha256(abi::encode(&(version, closed_key(link))));
    if placed::written_this_epoch(ctx, &crosspond, link, &letter)? {
        return Ok(Went::Nowhere);
    }
    let letters = closed(ctx, link, peer).await?;
    if letters.is_empty() {
        return Ok(Went::Nowhere);
    }
    let opening = Opening {
        link: peer,
        collects: true,
        version,
        takes_letters: opens_with_letters(ctx, link, &version)?,
    };
    let mut posted = Posted::open(ctx, opening, relays, &letters).await?;
    posted.finish(ctx).await?;
    let wrote = Op::Wrote {
        link,
        letter,
        stood: None,
    };
    hosted::submit(ctx, &wrote).await?;
    collected(ctx, link, &mut posted.stream).await?;
    Ok(Went::Through)
}

fn reads(version: &Version, op: Op) -> bool {
    carries(version, &Letter::Land(Box::new(op)))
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
    reads(version, closed)
}

pub(crate) fn tells_a_standing(version: &Version) -> bool {
    let stands = Op::Stands {
        link: 0,
        height: 0,
        header: None,
        rows: Vec::new(),
    };
    reads(version, stands)
}

fn opens_with_letters(ctx: &Ctx, link: LinkId, version: &Version) -> Result<bool, Error> {
    let known = placed::letters(ctx, &hosted::crosspond(ctx)?, link)?;
    let named = known.is_some_and(|letters| letters.known.contains(version));
    Ok(named && says_a_letter_once(version))
}

pub(crate) fn says_a_letter_once(version: &Version) -> bool {
    let wrote = Op::Wrote {
        link: 0,
        letter: [0; 32],
        stood: None,
    };
    reads(version, wrote)
}

async fn closed(ctx: &Ctx, link: LinkId, peer: LinkId) -> Result<Vec<Letter>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let theirs = placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken);
    let held = theirs.as_ref().and_then(|taken| taken.header);
    let from = placed::stands(ctx, &crosspond, link)?;
    let mut due = Vec::new();
    if told_anew(theirs.as_ref(), from) {
        due.extend(stands(ctx, peer, held, from).await?);
    }
    let mut proof = prove(ctx, vec![Row::newest(closed_key(link))]).await?;
    let Some(Found::Written { proof: written, .. }) = proof.found.pop() else {
        return Ok(Vec::new());
    };
    due.push(Op::Closed {
        link: peer,
        height: proof.height,
        header: carried(held, proof.height, proof.header),
        proof: written,
    });
    let mut letters = trusted(ctx, peer, theirs.as_ref(), &due).await?;
    letters.extend(due.into_iter().map(|op| Letter::Land(Box::new(op))));
    Ok(letters)
}

fn recording(
    ctx: &Ctx,
    crosspond: &str,
    link: LinkId,
    version: &Version,
) -> Result<Vec<(String, Version)>, Error> {
    match carries(version, &Letter::Records(Vec::new())) {
        true => placed::recording(ctx, crosspond, link),
        false => Ok(Vec::new()),
    }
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

pub(crate) async fn received(ctx: &Ctx, message: Message, from: &[u8]) -> Result<(), Error> {
    if !names(ctx, message.link, from)? {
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
    our_link(ctx, link)?;
    let mut hold = Hold::on(format!("moved/{link}"));
    let readable = VERSIONS.contains(&message.version);
    if !readable || !hold.take(ctx).await? {
        return hosted::finish(ctx, message.stream.id).await;
    }
    let named = introduced(ctx, &mut message.stream, link, from).await;
    hold.leave(ctx).await?;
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

async fn learned(ctx: &Ctx, link: LinkId, version: Version) -> Result<bool, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let row = placed::letters(ctx, &crosspond, link)?;
    let mut known = row.map(|letters| letters.known).unwrap_or_default();
    if !known.contains(&version) {
        known.push(version);
    }
    let reads_newer = newer(&version).iter().any(|newer| known.contains(newer));
    know(ctx, link, known).await?;
    Ok(reads_newer)
}

async fn show_newest(ctx: &Ctx, link: LinkId, peer: LinkId) -> Result<(), Error> {
    let meta = Meta::Message {
        link: peer,
        collects: false,
        version: chosen(ctx, link)?,
    };
    let shown = reached(ctx, &meta, &relays_of(ctx, link)?).await?;
    hosted::finish(ctx, shown.id).await
}

pub fn newer(version: &Version) -> &'static [Version] {
    let at = VERSIONS.iter().position(|known| known == version);
    at.map_or(&[], |at| &VERSIONS[at + 1..])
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
    name_ours(ctx, link).await
}

async fn name_ours(ctx: &Ctx, link: LinkId) -> Result<(), Error> {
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

struct Hold {
    name: Vec<u8>,
    held: bool,
}

impl Hold {
    fn on(name: String) -> Hold {
        Hold {
            name: name.into_bytes(),
            held: false,
        }
    }

    async fn take(&mut self, ctx: &Ctx) -> Result<bool, Error> {
        if !self.held {
            self.held = hosted::lock(ctx, self.name.clone()).await? != Lock::Busy;
        }
        Ok(self.held)
    }

    async fn leave(&mut self, ctx: &Ctx) -> Result<(), Error> {
        match std::mem::take(&mut self.held) {
            true => hosted::unlock(ctx, self.name.clone()).await,
            false => Ok(()),
        }
    }
}

pub(crate) async fn taking(ctx: &Ctx, mut message: Message, from: &[u8]) -> Result<(), Error> {
    let link = message.link;
    let readable = VERSIONS.contains(&message.version);
    let waits_on_no_one = readable && message.stream.waits_on_no_one();
    let mut hold = Hold::on(format!("served/{link}"));
    if !waits_on_no_one && !hold.take(ctx).await? {
        return hosted::finish(ctx, message.stream.id).await;
    }
    if !readable {
        let told = unknown(ctx, message.stream.id, link).await;
        hold.leave(ctx).await?;
        return told;
    }
    let mut took = take(ctx, &mut message.stream, link, &mut hold).await?;
    hold.leave(ctx).await?;
    let reading = std::mem::take(&mut took.reading);
    let both: [Run; 2] = [
        Box::pin(answer(ctx, message, from, took)),
        Box::pin(read_whole(ctx, link, reading)),
    ];
    all(both).await.into_iter().collect()
}

async fn tell_closed(ctx: &Ctx, mut message: Message, peer: LinkId) -> Result<(), Error> {
    let takes_letters = says_a_letter_once(&message.version);
    if !message.collects {
        message.version = newest_read(ctx, message.link, message.version)?;
    }
    if !tells_a_close(&message.version) {
        return hosted::finish(ctx, message.stream.id).await;
    }
    let letters = closed(ctx, message.link, peer).await?;
    respond(ctx, message, peer, &letters, takes_letters).await
}

async fn respond(
    ctx: &Ctx,
    message: Message,
    peer: LinkId,
    letters: &[Letter],
    takes_letters: bool,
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
    let opening = Opening {
        link: peer,
        collects: false,
        version,
        takes_letters,
    };
    let posted = Posted::open(ctx, opening, &relays_of(ctx, link)?, letters).await?;
    posted.finish(ctx).await
}

async fn answer(ctx: &Ctx, message: Message, from: &[u8], took: Took) -> Result<(), Error> {
    let link = message.link;
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return hosted::finish(ctx, message.stream.id).await;
    };
    let reads_newer = learned(ctx, link, message.version).await?;
    let holds_us_older = reads_newer && !ours.closed && !message.collects;
    if holds_us_older {
        show_newest(ctx, link, peer).await?;
    }
    let wants = !took.wants.is_empty() || !took.records.is_empty();
    let asks = match (ours.closed, took.closes) {
        (true, false) => true,
        (true, true) => message.collects,
        (false, false) => message.collects || wants,
        (false, true) => false,
    };
    let mut hold = Hold::on(format!("answering/{link}"));
    if !asks || !hold.take(ctx).await? {
        return hosted::finish(ctx, message.stream.id).await;
    }
    let told = match ours.closed {
        true => tell_closed(ctx, message, peer).await,
        false => tell(ctx, message, from, took, &ours, peer).await,
    };
    hold.leave(ctx).await?;
    told
}

async fn tell(
    ctx: &Ctx,
    message: Message,
    from: &[u8],
    took: Took,
    ours: &Link,
    peer: LinkId,
) -> Result<(), Error> {
    let link = message.link;
    let Took {
        theirs,
        wants,
        records,
        ..
    } = took;
    let crosspond = hosted::crosspond(ctx)?;
    let theirs = match theirs {
        Some(taken) => Some(taken),
        None => placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken),
    };
    let mut letters = Letters::default();
    if message.collects {
        let version = message.version;
        let owed = Owed::of(ctx, link, theirs.as_ref(), &version)?;
        let quiet = owed.is_empty() || owed.told_already(ctx, &crosspond, link)?;
        if !quiet {
            let proven = owed.proven(ctx, link, peer, ours).await?;
            if !proven.nothing_new(ctx, &crosspond, link)? {
                letters = proven;
            }
        }
    }
    tell_asked(ctx, peer, ours, theirs.as_ref(), &wants, &mut letters).await?;
    letters
        .after
        .extend(recorded(ctx, &crosspond, peer, &records).await?);
    letters.after.extend(serve(ctx, link, from, &wants).await?);
    let told = letters.told(ctx, peer, theirs.as_ref()).await?;
    let takes_letters = says_a_letter_once(&message.version);
    respond(ctx, message, peer, &told, takes_letters).await?;
    letters.wrote(ctx, link).await
}

async fn tell_asked(
    ctx: &Ctx,
    peer: LinkId,
    ours: &Link,
    theirs: Option<&Taken>,
    wants: &Wants,
    letters: &mut Letters,
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let held = theirs.and_then(|taken| taken.header);
    let kept = placed::spoken_roles(ctx, &crosspond)?;
    for role in wants.hearing.iter().filter(|role| kept.contains(role)) {
        if letters.says(role) {
            continue;
        }
        letters.due.extend(heard(ctx, peer, held, role).await?);
    }
    let pictured = pictures(ctx, &ours.name, peer, wants.pictures.clone()).await?;
    letters.due.extend(pictured);
    letters.after.extend(speaks_none(&wants.hearing, &kept));
    Ok(())
}

async fn recorded(
    ctx: &Ctx,
    crosspond: &str,
    peer: LinkId,
    records: &[(String, Version)],
) -> Result<Vec<Letter>, Error> {
    let mut letters = Vec::new();
    for (role, version) in records {
        let version = *version;
        letters.push(match speech::record(ctx, crosspond, role, version).await? {
            Some(record) => Letter::Land(Box::new(Op::Recorded {
                link: peer,
                version,
                record,
            })),
            None => Letter::Unrecorded { version },
        });
    }
    Ok(letters)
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

struct Opening {
    link: LinkId,
    collects: bool,
    version: Version,
    takes_letters: bool,
}

struct Posted<'a> {
    stream: Stream,
    rest: Vec<&'a Letter>,
}

impl<'a> Posted<'a> {
    async fn open(
        ctx: &Ctx,
        opening: Opening,
        relays: &[Relay],
        letters: &'a [Letter],
    ) -> Result<Posted<'a>, Error> {
        let Opening {
            link,
            collects,
            version,
            takes_letters,
        } = opening;
        let carried = letters.iter().filter(|letter| carries(&version, letter));
        let carried: Vec<&Letter> = carried.collect();
        let (meta, rest) = match takes_letters {
            true => wire::opening(link, collects, version, &carried),
            false => {
                let meta = Meta::Message {
                    link,
                    collects,
                    version,
                };
                (meta, carried)
            }
        };
        let stream = reached(ctx, &meta, relays).await?;
        Ok(Posted { stream, rest })
    }

    async fn finish(&self, ctx: &Ctx) -> Result<(), Error> {
        for letter in &self.rest {
            self.stream.send(ctx, *letter).await?;
        }
        hosted::finish(ctx, self.stream.id).await
    }
}

pub(crate) async fn trusted(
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

pub fn speaks_none(asked: &[String], kept: &[String]) -> Vec<Letter> {
    asked
        .iter()
        .filter(|role| !kept.contains(*role))
        .map(|role| Letter::Unspoken { role: role.clone() })
        .collect()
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
    closes: bool,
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

async fn take(
    ctx: &Ctx,
    stream: &mut Stream,
    link: LinkId,
    hold: &mut Hold,
) -> Result<Took, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut took = Took::default();
    let mut bringing: Option<Bringing> = None;
    loop {
        if bringing.is_some() {
            hold.leave(ctx).await?;
        }
        let waits_on_no_one = bringing.is_some() || stream.waits_on_no_one();
        if !waits_on_no_one && !hold.take(ctx).await? {
            break;
        }
        let letter = match stream.next::<Letter>(ctx).await {
            Ok(Some(letter)) => letter,
            Ok(None) => break,
            Err(error) => {
                took.ran("the rest of a letter", Err(error));
                if let Some(mut cut) = bringing.take() {
                    cut.hold.leave(ctx).await?;
                }
                break;
            }
        };
        match letter {
            Letter::Land(op) => {
                match op.as_ref() {
                    Op::Reported { taken, .. } => took.theirs = Some(taken.clone()),
                    Op::Closed { .. } => took.closes = true,
                    _ => {}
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
                let landed = unserved(ctx, link, request, why).await;
                took.ran("Unserved", landed);
            }
            Letter::Blob { request, kind, .. } => {
                if let Some(done) = bringing.take() {
                    let landed = done.end(ctx).await;
                    took.ran("Blob", landed);
                }
                bringing = Bringing::start(ctx, link, request, kind).await?;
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

async fn unserved(ctx: &Ctx, link: LinkId, request: u64, why: String) -> Result<(), Error> {
    let mut hold = Hold::on(format!("carriage/{request}"));
    let already_coming = !hold.take(ctx).await?;
    if already_coming {
        return Ok(());
    }
    let failed = ended(ctx, link, request, Op::Failed { request, why }).await;
    hold.leave(ctx).await?;
    failed
}

fn awaited(ctx: &Ctx, link: LinkId, request: u64) -> Result<Option<Carriage>, Error> {
    let carriage = placed::carriage(ctx, &hosted::crosspond(ctx)?, request)?;
    Ok(carriage.filter(|carriage| {
        let claimed = matches!(carriage.state, Carrying::Claimed { .. });
        carriage.link == link && claimed
    }))
}

async fn ended(ctx: &Ctx, link: LinkId, request: u64, end: Op) -> Result<(), Error> {
    match awaited(ctx, link, request)? {
        Some(_) => hosted::submit(ctx, &end).await,
        None => Ok(()),
    }
}

pub fn fits(held: usize, part: usize, asked: u64) -> bool {
    u64::try_from(held.saturating_add(part)).is_ok_and(|brought| brought <= asked)
}

struct Bringing {
    hold: Hold,
    request: u64,
    kind: String,
    carriage: Carriage,
    body: Vec<u8>,
    over: bool,
}

impl Bringing {
    async fn start(
        ctx: &Ctx,
        link: LinkId,
        request: u64,
        kind: String,
    ) -> Result<Option<Bringing>, Error> {
        let Some(carriage) = awaited(ctx, link, request)? else {
            return Ok(None);
        };
        let mut hold = Hold::on(format!("carriage/{request}"));
        if !hold.take(ctx).await? {
            return Ok(None);
        }
        Ok(Some(Bringing {
            hold,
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

    async fn end(mut self, ctx: &Ctx) -> Result<(), Error> {
        let ended = self.ended(ctx).await;
        self.hold.leave(ctx).await?;
        self::ended(ctx, self.carriage.link, self.request, ended).await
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
    let ends_it = matches!(
        op,
        Op::Header { .. } | Op::Stands { .. } | Op::Closed { .. }
    );
    let takes_it = !ours.closed || (ends_it && placed::untold(ctx, &crosspond, link)?);
    if !takes_it {
        return Ok(false);
    }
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
        Op::Heard {
            role,
            versions,
            height,
            ..
        } => placed::hears(ctx, &crosspond, link, role, *height, versions)?,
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
        _ => true,
    })
}
