//! One-way letters between linked networks' relays: each end writes what the other lacks, by the
//! row it last proved of where it stands, and finishes; a letter that arrives is landed as this
//! node, and what it wants goes back as a letter of this end's own.
use abi::role::halo::{Coordinators, Lock, StreamId};
use abi::{BLOCK_BYTES, BlobId};
use crosspond::placed;
use crosspond::walk::Sought;
use crosspond_contract::{
    Carriage, Carrying, Letters as Formats, Link, LinkId, Op, Place, Relay, Row, Rows, StateProof,
    Taken, Version, Way, closed_key, older, reads_key,
};
use program::awaiting::{Call, all};
use program::{Ctx, Error, code};

use crate::carried::offered;
use crate::owed::{
    Counted, Letters, Owed, another_letter_brings, asks_anything, blob_asked, bringing, coming,
    heard, reported, stands, told_anew, wanted,
};
use crate::relay::{
    Run, Trusting, Went, alone, catch_up, our_link, pictures, proven, reach, relays_of, rotated,
    stuck,
};
use crate::served::{UNLANDABLE, landable, names};
use crate::versions::{RECORDS, VERSIONS};
use crate::wire::{Failed, Letter, Meta, Stream, Theirs, Wants};
use crate::{carried as speech, hosted, wire};

pub(crate) async fn deliver(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    relays: &[Relay],
) -> Result<Went, Failed> {
    let crosspond = hosted::crosspond(ctx)?;
    if asks_instead(ctx, &crosspond, link)? {
        return Ok(waits_to_be_asked(ctx, &crosspond, link)?);
    }
    if reads_more(ctx, &crosspond, link).await? {
        return Ok(Went::Nowhere);
    }
    if stands_anew(ctx, &crosspond, link).await? {
        return Ok(Went::Nowhere);
    }
    let version = match chosen(ctx, link)? {
        Ok(version) => version,
        Err(no_common_format) => return Ok(Went::Waits(no_common_format)),
    };
    let theirs = placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken);
    let mut owed = Owed::of(ctx, link, theirs.as_ref(), &version)?;
    owed.wanted = wanted(ctx, link).await?;
    owed.records = recording(ctx, &crosspond, link, &version)?;
    if owed.is_empty() {
        return Ok(match owed.wanted.one_is_coming {
            true => Went::Said,
            false => Went::Through,
        });
    }
    if owed.told_already(ctx, &crosspond, link)? {
        return Ok(Went::Told);
    }
    let opening = Opening {
        peer,
        collects: false,
        version,
        takes_letters: opens_with_letters(ctx, link, &version)?,
    };
    let mut letters = owed.proven(ctx, link, ours).await?;
    let Some(counted) = letters.claimed(ctx, &crosspond, link).await? else {
        return Ok(Went::Nowhere);
    };
    match write(ctx, link, opening, relays, theirs.as_ref(), letters).await {
        Ok(unsaid) => Ok(Went::Wrote {
            counted,
            unsaid: left_out(&unsaid),
        }),
        Err(error) => {
            counted.let_go(ctx).await?;
            Err(error)
        }
    }
}

async fn write(
    ctx: &Ctx,
    link: LinkId,
    opening: Opening,
    relays: &[Relay],
    theirs: Option<&Taken>,
    mut letters: Letters,
) -> Result<Vec<String>, Failed> {
    let from = placed::stands(ctx, &hosted::crosspond(ctx)?, link)?;
    let lacks_ours = told_anew(theirs, from) || !newer(&opening.version).is_empty();
    let names_ours = letters.stands() && lacks_ours;
    if names_ours {
        name_ours(ctx, link).await?;
    }
    let mut unsaid = std::mem::take(&mut letters.unsaid);
    let told = letters.told(ctx, opening.peer, theirs).await?;
    let told = spelt(&opening.version, told, &mut unsaid);
    let posted = Posted::open(ctx, link, opening, relays, &told).await?;
    posted.finish(ctx).await?;
    Ok(unsaid)
}

pub fn wanting(
    version: &Version,
    mut wants: Wants,
    blobs: Vec<Rows>,
) -> (Vec<Letter>, Vec<String>) {
    let by_rows = Letter::Carries(blobs.clone());
    let reads_rows = carries(version, &by_rows);
    let mut letters = Vec::new();
    let mut unsaid = Vec::new();
    match (blobs.is_empty(), reads_rows) {
        (true, _) => {}
        (false, true) => letters.push(by_rows),
        (false, false) => {
            for blob in &blobs {
                match older::asking(blob) {
                    Ok(asking) => wants.carriages.extend(asking),
                    Err(error) => unsaid.push(error.message),
                }
            }
        }
    }
    if !wants.is_empty() {
        letters.push(Letter::Wants(wants));
    }
    (letters, unsaid)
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

async fn read_whole(ctx: &Ctx, link: LinkId, mut reading: Reading) -> Result<(), Error> {
    let brought = std::mem::take(&mut reading.brought);
    let both: [Run; 2] = [
        Box::pin(judged(ctx, link, reading)),
        Box::pin(settled(ctx, brought)),
    ];
    all(both).await.into_iter().collect()
}

async fn settled(ctx: &Ctx, brought: Vec<Brought>) -> Result<(), Error> {
    let mut taken = Vec::new();
    let mut ended = Ok(());
    for brought in brought {
        match brought.settled(ctx).await {
            Ok(received) => taken.extend(received),
            Err(refused) => ended = Err(refused),
        }
    }
    hosted::taken(ctx, taken).await?;
    ended
}

async fn judged(ctx: &Ctx, link: LinkId, reading: Reading) -> Result<(), Error> {
    let Reading {
        refused,
        sent,
        last,
        ..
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
        why = Some(refusal(&named(op), &error));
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
            return Ok(Some(refusal(&named(&op), &error)));
        }
    }
    Ok(None)
}

async fn reached(ctx: &Ctx, link: LinkId, meta: &Meta, relays: &[Relay]) -> Result<Stream, Failed> {
    let unnamed = || program::wrong_state("the linked network names no relay to write to");
    let stream = reach(ctx, link, meta, relays).await?;
    Ok(stream.ok_or_else(unnamed)?)
}

pub(crate) async fn closing(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    relays: &[Relay],
) -> Result<Went, Failed> {
    let crosspond = hosted::crosspond(ctx)?;
    if !placed::untold(ctx, &crosspond, link)? {
        return Ok(Went::Through);
    }
    let version = match chosen(ctx, link)? {
        Ok(version) => version,
        Err(no_common_format) => return Ok(Went::Waits(no_common_format)),
    };
    if !tells_a_close(&version) {
        return Ok(Went::Waits(
            "the other end reads no letter that says a link closed: it is told once it says it does"
                .to_owned(),
        ));
    }
    let letter = ctx.sha256(abi::encode(&(version, closed_key(link))));
    if placed::written_this_epoch(ctx, &crosspond, link, &letter)? {
        return Ok(Went::Told);
    }
    let letters = closed(ctx, link, peer).await?;
    if letters.is_empty() {
        return Ok(Went::Nowhere);
    }
    let opening = Opening {
        peer,
        collects: true,
        version,
        takes_letters: opens_with_letters(ctx, link, &version)?,
    };
    let mut unsaid = Vec::new();
    let letters = spelt(&version, letters, &mut unsaid);
    let mut posted = Posted::open(ctx, link, opening, relays, &letters).await?;
    posted.finish(ctx).await?;
    let wrote = Op::Wrote {
        link,
        letter,
        stood: None,
    };
    hosted::submit(ctx, &wrote).await?;
    collected(ctx, link, &mut posted.stream).await?;
    all_said(&unsaid)?;
    Ok(Went::Said)
}

fn reads_a(version: &Version, key: Vec<u8>, value: Vec<u8>) -> bool {
    let row = Row {
        key,
        value,
        proof: StateProof {
            location: 0,
            proof: Vec::new(),
        },
    };
    let rows = Rows {
        height: 0,
        header: None,
        rows: vec![row],
    };
    spelled(version, Letter::rows(0, rows)).is_ok()
}

fn tells_a_close(version: &Version) -> bool {
    reads_a(version, closed_key(0), Vec::new())
}

pub(crate) fn tells_a_standing(version: &Version) -> bool {
    reads_a(version, reads_key(), abi::encode(&0_u8))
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
    carries(version, &Letter::land(wrote))
}

async fn closed(ctx: &Ctx, link: LinkId, peer: LinkId) -> Result<Vec<Letter>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let theirs = placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken);
    let held = theirs.as_ref().and_then(|taken| taken.header);
    let from = placed::stands(ctx, &crosspond, link)?;
    let mut due = Vec::new();
    if told_anew(theirs.as_ref(), from) {
        due.extend(stands(ctx, held, from, None).await?);
    }
    let closed = proven(ctx, held, vec![Sought::newest(closed_key(link))]).await?;
    if closed.rows.is_empty() {
        return Ok(Vec::new());
    }
    due.push(closed);
    let mut letters = trusted(ctx, peer, theirs.as_ref(), &due).await?;
    letters.extend(due.into_iter().map(|rows| Letter::rows(peer, rows)));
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

pub fn spelled(version: &Version, letter: Letter) -> Result<Vec<Letter>, Error> {
    if carries(version, &letter) {
        return Ok(vec![letter]);
    }
    let unread = || program::wrong_state("the other network's relay reads no such letter yet");
    let Letter::Land(op) = letter else {
        return Err(unread());
    };
    let Op::Rows { link, rows } = *op else {
        return Err(unread());
    };
    let older: Vec<Letter> = (older::ops(link, &rows)?.into_iter())
        .map(Letter::land)
        .collect();
    match older.iter().all(|letter| carries(version, letter)) {
        true => Ok(older),
        false => Err(unread()),
    }
}

fn spelt(version: &Version, letters: Vec<Letter>, unsaid: &mut Vec<String>) -> Vec<Letter> {
    let mut told = Vec::new();
    for letter in letters {
        match spelled(version, letter) {
            Ok(letters) => told.extend(letters),
            Err(error) => unsaid.push(error.message),
        }
    }
    told
}

fn left_out(unsaid: &[String]) -> Option<String> {
    let whole = unsaid.is_empty();
    (!whole).then(|| format!("the other end was not told: {}", unsaid.join("; ")))
}

fn all_said(unsaid: &[String]) -> Result<(), Error> {
    left_out(unsaid).map_or(Ok(()), |why| Err(program::wrong_state(why)))
}

pub(crate) async fn received(ctx: &Ctx, message: Message, from: &[u8]) -> Result<(), Error> {
    if !message.collects {
        hosted::finish(ctx, message.stream.id).await?;
    }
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

impl Message {
    async fn done(&self, ctx: &Ctx) -> Result<(), Error> {
        match self.collects {
            true => hosted::finish(ctx, self.stream.id).await,
            false => Ok(()),
        }
    }
}

async fn moved(ctx: &Ctx, mut message: Message, from: &[u8]) -> Result<(), Error> {
    let link = message.link;
    our_link(ctx, link)?;
    let mut hold = Hold::on(format!("moved/{link}"));
    let readable = VERSIONS.contains(&message.version);
    if !readable || !hold.take(ctx).await? {
        return message.done(ctx).await;
    }
    let named = introduced(ctx, &mut message.stream, link, from).await;
    hold.leave(ctx).await?;
    let Ok(Some(proven)) = named else {
        return message.done(ctx).await;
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
    let peer = our_link(ctx, link)?.peer.unwrap_or_default();
    let most = usize::try_from(crosspond_contract::MAX_PAGE).unwrap_or(usize::MAX);
    let mut headers = Vec::new();
    while let Some(Letter::Land(op)) = stream.next::<Letter>(ctx).await? {
        match *op {
            Op::Header { link: to, header } if to == link && headers.len() < most => {
                headers.push(header);
            }
            op if landable(&op, link) => {
                let Some((_, rows)) = older::rows(&op, peer) else {
                    return Ok(None);
                };
                let halos = placed::moved(ctx, &crosspond, link, &headers, &rows)?;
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

fn chosen(ctx: &Ctx, link: LinkId) -> Result<Result<Version, String>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let known = placed::letters(ctx, &crosspond, link)?;
    Ok(chosen_of(known.as_ref()).ok_or_else(|| {
        let theirs = known.map(|letters| letters.known).unwrap_or_default();
        format!("no letter format in common: the other end knows {theirs:02x?}")
    }))
}

fn newest_read(ctx: &Ctx, link: LinkId, shown: Version) -> Result<Version, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut known = placed::letters(ctx, &crosspond, link)?;
    if let Some(letters) = known.as_mut() {
        letters.known.push(shown);
    }
    Ok(chosen_of(known.as_ref()).unwrap_or(shown))
}

fn asks_instead(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<bool, Error> {
    let formats = placed::letters(ctx, crosspond, link)?;
    Ok(formats.is_some_and(|formats| formats.known.is_empty()))
}

fn waits_to_be_asked(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<Went, Error> {
    if asks_anything(ctx, crosspond, link)? {
        return Ok(Went::Waits(
            "the other end reads no letter, so what is asked of it waits until it does".to_owned(),
        ));
    }
    let (owed, _) = placed::outbound(ctx, crosspond, link, 0, Some(1))?;
    Ok(match owed.is_empty() {
        true => Went::Through,
        false => Went::Waits(
            "the other end reads no letter, and is told what it is owed when its relay asks"
                .to_owned(),
        ),
    })
}

pub(crate) async fn knows_none(ctx: &Ctx, link: LinkId) -> Result<(), Error> {
    know(ctx, link, Vec::new()).await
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

async fn learned(ctx: &Ctx, link: LinkId, version: Version) -> Result<Option<Version>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let row = placed::letters(ctx, &crosspond, link)?;
    let mut known = row.map(|letters| letters.known).unwrap_or_default();
    if !known.contains(&version) {
        known.push(version);
    }
    let mut newest_first = newer(&version).iter().rev();
    let reads = newest_first.find(|newer| known.contains(newer)).copied();
    know(ctx, link, known).await?;
    Ok(reads)
}

async fn show_newest(ctx: &Ctx, link: LinkId, peer: LinkId) -> Result<(), Error> {
    let mut hold = Hold::on(format!("showing/{link}"));
    if !hold.take(ctx).await? {
        return Ok(());
    }
    let shown = shows_newest(ctx, link, peer).await;
    hold.leave(ctx).await?;
    shown
}

async fn shows_newest(ctx: &Ctx, link: LinkId, peer: LinkId) -> Result<(), Error> {
    let meta = Meta::Message {
        link: peer,
        collects: false,
        version: chosen(ctx, link)?.map_err(program::wrong_state)?,
    };
    let shown = reached(ctx, link, &meta, &relays_of(ctx, link)?).await?;
    Ok(shown.said(ctx).await?)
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

pub fn introducing(reads: &Version) -> Option<Letter> {
    let letter = Letter::Knows(VERSIONS.to_vec());
    carries(reads, &letter).then_some(letter)
}

async fn unknown(ctx: &Ctx, message: &Message) -> Result<(), Error> {
    message.done(ctx).await?;
    Ok(name_ours(ctx, message.link).await?)
}

async fn name_ours(ctx: &Ctx, link: LinkId) -> Result<(), Failed> {
    let Some(peer) = our_link(ctx, link)?.peer else {
        return Ok(());
    };
    let meta = Meta::Versions {
        link: peer,
        known: VERSIONS.to_vec(),
    };
    match reach(ctx, link, &meta, &relays_of(ctx, link)?).await? {
        Some(back) => Ok(back.said(ctx).await?),
        None => Ok(()),
    }
}

pub(crate) struct Hold {
    name: Vec<u8>,
    held: bool,
}

impl Hold {
    pub(crate) fn on(name: impl Into<Vec<u8>>) -> Hold {
        Hold {
            name: name.into(),
            held: false,
        }
    }

    pub(crate) async fn take(&mut self, ctx: &Ctx) -> Result<bool, Error> {
        if !self.held {
            self.held = hosted::lock(ctx, self.name.clone()).await? != Lock::Busy;
        }
        Ok(self.held)
    }

    pub(crate) async fn leave(&mut self, ctx: &Ctx) -> Result<(), Error> {
        match std::mem::take(&mut self.held) {
            true => hosted::unlock(ctx, self.name.clone()).await,
            false => Ok(()),
        }
    }
}

/// A letter over a link that closed before its other end was known: a link there is paired with it, and
/// what it says can be proven only once this end knows which.
async fn asks_who_wrote(ctx: &Ctx, message: Message) -> Result<(), Error> {
    message.done(ctx).await?;
    let link = message.link;
    let asks_already = placed::untold(ctx, &hosted::crosspond(ctx)?, link)?;
    let nobody_to_ask = relays_of(ctx, link)?.is_empty();
    match asks_already || nobody_to_ask {
        true => Ok(()),
        false => hosted::submit(ctx, &Op::End { link }).await,
    }
}

/// A letter over a link whose other end is not known yet is most often that end's first word, once its
/// people said yes: the link is confirmed before it is read.
pub(crate) async fn taking(ctx: &Ctx, mut message: Message, from: &[u8]) -> Result<(), Error> {
    let link = message.link;
    let ours = our_link(ctx, link)?;
    match (ours.peer, ours.closed) {
        (Some(_), _) => {}
        (None, true) => return asks_who_wrote(ctx, message).await,
        (None, false) => {
            let looked = alone(ctx, link, &relays_of(ctx, link)?).await;
            if our_link(ctx, link)?.peer.is_none() {
                message.done(ctx).await?;
                return looked;
            }
        }
    }
    let readable = VERSIONS.contains(&message.version);
    let waits_on_no_one = readable && message.stream.waits_on_no_one();
    let mut hold = Hold::on(format!("served/{link}"));
    if !waits_on_no_one && !hold.take(ctx).await? {
        return message.done(ctx).await;
    }
    if !readable {
        let told = unknown(ctx, &message).await;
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

async fn tell_closed(ctx: &Ctx, mut message: Message, peer: LinkId) -> Result<Answered, Error> {
    let takes_letters = says_a_letter_once(&message.version);
    if !message.collects {
        message.version = newest_read(ctx, message.link, message.version)?;
    }
    if !tells_a_close(&message.version) {
        message.done(ctx).await?;
        return Ok(Answered::default());
    }
    let letters = closed(ctx, message.link, peer).await?;
    let unsaid = respond(ctx, message, peer, letters, None, takes_letters).await?;
    Ok(Answered {
        counted: None,
        unsaid,
    })
}

fn says_closed(said: &Rows) -> bool {
    let closed = |row: &Row| matches!(Place::of(&row.key), Some(Place::Closed { .. }));
    said.rows.iter().any(closed)
}

async fn respond(
    ctx: &Ctx,
    message: Message,
    peer: LinkId,
    letters: Vec<Letter>,
    knows: Option<Letter>,
    takes_letters: bool,
) -> Result<Vec<String>, Error> {
    let mut unsaid = Vec::new();
    let mut letters = spelt(&message.version, letters, &mut unsaid);
    letters.extend(knows);
    if message.collects {
        for letter in &letters {
            message.stream.send(ctx, letter).await?;
        }
        message.done(ctx).await?;
        return Ok(unsaid);
    }
    if letters.is_empty() {
        return Ok(unsaid);
    }
    let opening = Opening {
        peer,
        collects: false,
        version: message.version,
        takes_letters,
    };
    let relays = relays_of(ctx, message.link)?;
    let posted = Posted::open(ctx, message.link, opening, &relays, &letters).await?;
    posted.finish(ctx).await?;
    Ok(unsaid)
}

async fn answer(ctx: &Ctx, message: Message, from: &[u8], took: Took) -> Result<(), Error> {
    let link = message.link;
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return message.done(ctx).await;
    };
    let reads_newer = learned(ctx, link, message.version).await?;
    let holds_us_older = reads_newer.is_some() && !ours.closed;
    let knows = match (holds_us_older, message.collects) {
        (true, true) => reads_newer.as_ref().and_then(introducing),
        (true, false) => {
            show_newest(ctx, link, peer).await?;
            None
        }
        (false, _) => None,
    };
    let wants = !took.wants.is_empty() || !took.blobs.is_empty() || !took.records.is_empty();
    let asks = match (ours.closed, took.closes) {
        (true, false) => true,
        (true, true) => message.collects,
        (false, false) => message.collects || wants,
        (false, true) => false,
    };
    let mut hold = Hold::on(format!("answering/{link}"));
    if !asks || !hold.take(ctx).await? {
        return message.done(ctx).await;
    }
    let answered = match ours.closed {
        true => tell_closed(ctx, message, peer).await,
        false => tell(ctx, message, from, took, &ours, peer, knows).await,
    };
    hold.leave(ctx).await?;
    let Answered { counted, unsaid } = answered?;
    if let Some(counted) = counted {
        counted.recorded(ctx, link).await?;
    }
    all_said(&unsaid)
}

#[derive(Default)]
struct Answered {
    counted: Option<Counted>,
    unsaid: Vec<String>,
}

async fn tell(
    ctx: &Ctx,
    message: Message,
    from: &[u8],
    took: Took,
    ours: &Link,
    peer: LinkId,
    knows: Option<Letter>,
) -> Result<Answered, Error> {
    let link = message.link;
    let Took {
        theirs,
        wants,
        blobs,
        records,
        ..
    } = took;
    let crosspond = hosted::crosspond(ctx)?;
    let theirs = match theirs {
        Some(taken) => Some(taken),
        None => placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken),
    };
    let mut letters = Letters::default();
    let mut counted = None;
    if message.collects {
        let version = message.version;
        let owed = Owed::of(ctx, link, theirs.as_ref(), &version)?;
        let quiet = owed.is_empty() || owed.told_already(ctx, &crosspond, link)?;
        if !quiet {
            let mut proven = owed.proven(ctx, link, ours).await?;
            counted = proven.claimed(ctx, &crosspond, link).await?;
            if counted.is_some() {
                letters = proven;
            }
        }
    }
    tell_asked(ctx, peer, ours, theirs.as_ref(), &wants, &mut letters).await?;
    letters
        .after
        .extend(recorded(ctx, &crosspond, peer, &records).await?);
    let served = serve(ctx, link, from, &blobs, &mut letters.unsaid);
    letters.after.extend(served);
    let mut unsaid = std::mem::take(&mut letters.unsaid);
    let told = letters.told(ctx, peer, theirs.as_ref()).await?;
    let takes_letters = says_a_letter_once(&message.version);
    unsaid.extend(respond(ctx, message, peer, told, knows, takes_letters).await?);
    Ok(Answered { counted, unsaid })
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
        letters.due.extend(heard(ctx, held, role).await?);
    }
    let pictured = pictures(ctx, &ours.name, peer, wants.pictures.clone()).await?;
    letters.pictures.extend(pictured);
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
            Some(record) => Letter::land(Op::Recorded {
                link: peer,
                version,
                record,
            }),
            None => Letter::Unrecorded { version },
        });
    }
    Ok(letters)
}

/// `peer` is the link's number at the other end, which a letter names it by; ours goes beside it.
struct Opening {
    peer: LinkId,
    collects: bool,
    version: Version,
    takes_letters: bool,
}

struct Posted<'a> {
    stream: Stream,
    collects: bool,
    rest: Vec<&'a Letter>,
}

impl<'a> Posted<'a> {
    async fn open(
        ctx: &Ctx,
        link: LinkId,
        opening: Opening,
        relays: &[Relay],
        letters: &'a [Letter],
    ) -> Result<Posted<'a>, Failed> {
        let Opening {
            peer,
            collects,
            version,
            takes_letters,
        } = opening;
        let carried: Vec<&Letter> = letters.iter().collect();
        let (meta, rest) = match takes_letters {
            true => wire::opening(peer, collects, version, &carried),
            false => {
                let meta = Meta::Message {
                    link: peer,
                    collects,
                    version,
                };
                (meta, carried)
            }
        };
        let stream = reached(ctx, link, &meta, relays).await?;
        Ok(Posted {
            stream,
            collects,
            rest,
        })
    }

    async fn finish(&self, ctx: &Ctx) -> Result<(), Theirs> {
        for letter in &self.rest {
            self.stream.send(ctx, *letter).await?;
        }
        match self.collects {
            true => self.stream.finish(ctx).await,
            false => self.stream.said(ctx).await,
        }
    }
}

pub(crate) async fn trusted(
    ctx: &Ctx,
    peer: LinkId,
    theirs: Option<&Taken>,
    due: impl IntoIterator<Item = &Rows>,
) -> Result<Vec<Letter>, Error> {
    let Some(taken) = theirs else {
        return Ok(Vec::new());
    };
    let mut trusting = Trusting::reported(taken);
    if !due.into_iter().any(|rows| rotated(rows, &trusting)) {
        return Ok(Vec::new());
    }
    let mut headers: Vec<Letter> = Vec::new();
    let page = async |_: &mut Vec<Letter>, after: Option<u64>| hosted::changes(ctx, after).await;
    let header = async |headers: &mut Vec<Letter>, header| {
        headers.push(Letter::land(Op::Header { link: peer, header }));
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

pub(crate) fn may_pass(refused: &Error) -> bool {
    [code::STALE, code::NOT_YET].contains(&refused.code.as_str())
}

fn serve(
    ctx: &Ctx,
    link: LinkId,
    from: &[u8],
    blobs: &[Rows],
    unsaid: &mut Vec<String>,
) -> Vec<Letter> {
    let mut letters = Vec::new();
    for asking in blobs {
        let Some(request) = blob_asked(asking) else {
            continue;
        };
        let held = match offered(ctx, link, from, request, asking) {
            Ok(held) => held,
            Err(refused) if may_pass(&refused) => {
                unsaid.push(refusal(&format!("request {request}"), &refused));
                continue;
            }
            Err(refused) => {
                letters.push(Letter::Unserved {
                    request,
                    why: refused.message,
                });
                continue;
            }
        };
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
    letters
}

pub fn part_bytes() -> usize {
    BLOCK_BYTES - abi::encode(&Letter::Part(Vec::new())).len()
}

#[derive(Default)]
struct Took {
    theirs: Option<Taken>,
    wants: Wants,
    blobs: Vec<Rows>,
    records: Vec<(String, Version)>,
    closes: bool,
    reading: Reading,
}

#[derive(Default)]
struct Reading {
    refused: Option<String>,
    sent: Vec<Op>,
    last: Option<Op>,
    brought: Vec<Brought>,
}

impl Took {
    async fn end(&mut self, ctx: &Ctx, done: Bringing) {
        match done.end(ctx).await {
            Ok(brought) => self.reading.brought.extend(brought),
            Err(error) => self.ran("Blob", Err(error)),
        }
    }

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
    let peer = our_link(ctx, link)?.peer.unwrap_or_default();
    let mut took = Took::default();
    let mut bringing: Option<Bringing> = None;
    let mut brings_blobs = false;
    loop {
        if brings_blobs {
            hold.leave(ctx).await?;
        }
        let waits_on_no_one = brings_blobs || stream.waits_on_no_one();
        if !waits_on_no_one && !hold.take(ctx).await? {
            break;
        }
        let letter = match stream.next::<Letter>(ctx).await {
            Ok(Some(letter)) => letter,
            Ok(None) => break,
            Err(Theirs(error)) => {
                took.ran("the rest of a letter", Err(error));
                if let Some(cut) = bringing.take() {
                    cut.let_go(ctx).await?;
                }
                break;
            }
        };
        match letter {
            Letter::Land(op) => {
                if let Some((_, said)) = older::rows(&op, peer) {
                    took.theirs = reported(&said).or(took.theirs);
                    took.closes |= says_closed(&said);
                }
                let what = named(&op);
                let landed = took.land(ctx, link, *op).await;
                took.ran(&what, landed);
            }
            Letter::Wants(wants) => {
                took.blobs.extend(wants.carriages.iter().map(older::asked));
                took.wants = wants;
            }
            Letter::Carries(blobs) => took.blobs.extend(blobs),
            Letter::Knows(known) => {
                let kept = know(ctx, link, known).await;
                took.ran("Knows", kept);
            }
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
                let ours = bringing.as_ref().map(|bringing| bringing.request);
                let landed = unserved(ctx, link, request, why, ours).await;
                took.ran("Unserved", landed);
            }
            Letter::Blob { request, kind, .. } => {
                brings_blobs = true;
                let next = Bringing::start(ctx, link, request, kind).await;
                if let Some(done) = bringing.take() {
                    took.end(ctx, done).await;
                }
                bringing = next.unwrap_or_else(|error| {
                    took.ran("Blob", Err(error));
                    None
                });
            }
            Letter::Part(part) => {
                if let Some(brought) = bringing.as_mut() {
                    brought.part(ctx, &part).await?;
                }
            }
        }
    }
    if let Some(done) = bringing {
        took.end(ctx, done).await;
    }
    took.records
        .truncate(usize::try_from(crosspond_contract::MAX_PAGE).unwrap_or(usize::MAX));
    Ok(took)
}

fn named(op: &Op) -> String {
    if let Op::Rows { rows, .. } = op {
        let place = rows.rows.iter().find_map(|row| Place::of(&row.key));
        return place.map_or_else(|| "Rows".to_owned(), |place| place.to_string());
    }
    let written = format!("{op:?}");
    let variant = written.split([' ', '{', '(']).next();
    variant.unwrap_or_default().to_owned()
}

async fn unserved(
    ctx: &Ctx,
    link: LinkId,
    request: u64,
    why: String,
    ours: Option<u64>,
) -> Result<(), Error> {
    match another_letter_brings(ctx, link, ours).await? {
        true => Ok(()),
        false => failed(ctx, link, request, why).await,
    }
}

fn awaited(ctx: &Ctx, link: LinkId, request: u64) -> Result<Option<Carriage>, Error> {
    let carriage = placed::carriage(ctx, &hosted::crosspond(ctx)?, request)?;
    Ok(carriage.filter(|carriage| {
        let claimed = matches!(carriage.state, Carrying::Claimed { .. });
        carriage.link == link && claimed
    }))
}

async fn failed(ctx: &Ctx, link: LinkId, request: u64, why: String) -> Result<(), Error> {
    match awaited(ctx, link, request)? {
        Some(_) => hosted::submit(ctx, &Op::Failed { request, why }).await,
        None => Ok(()),
    }
}

pub fn fits(held: usize, part: usize, asked: u64) -> bool {
    u64::try_from(held.saturating_add(part)).is_ok_and(|brought| brought <= asked)
}

/// A blob a letter brings: no other letter brings it beside this one, and none asks for it.
struct Bringing {
    request: u64,
    kind: String,
    carriage: Carriage,
    body: Vec<u8>,
    over: bool,
    brought_once: Hold,
    coming: Hold,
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
        if hosted::holds(ctx, &carriage).await? {
            return Ok(None);
        }
        let mut brought_once = bringing(request);
        if !brought_once.take(ctx).await? {
            return Ok(None);
        }
        let mut coming = coming(request);
        coming.take(ctx).await?;
        Ok(Some(Bringing {
            request,
            kind,
            carriage,
            body: Vec::new(),
            over: false,
            brought_once,
            coming,
        }))
    }

    async fn part(&mut self, ctx: &Ctx, part: &[u8]) -> Result<(), Error> {
        self.coming.take(ctx).await?;
        if self.over || !fits(self.body.len(), part.len(), self.carriage.len) {
            self.over = true;
            self.body = Vec::new();
            return Ok(());
        }
        self.body.extend_from_slice(part);
        Ok(())
    }

    async fn end(mut self, ctx: &Ctx) -> Result<Option<Brought>, Error> {
        let put = self.put(ctx).await;
        let Ok(Some(bundle)) = put else {
            self.let_go(ctx).await?;
            return put.map(|_| None);
        };
        self.coming.leave(ctx).await?;
        let request = self.request;
        Ok(Some(Brought {
            received: hosted::landing(ctx, &Op::Received { request })?,
            bringing: self,
            bundle,
        }))
    }

    async fn let_go(mut self, ctx: &Ctx) -> Result<(), Error> {
        self.coming.leave(ctx).await?;
        self.brought_once.leave(ctx).await
    }

    async fn put(&mut self, ctx: &Ctx) -> Result<Option<u64>, Error> {
        let (link, request) = (self.carriage.link, self.request);
        if awaited(ctx, link, request)?.is_none() {
            return Ok(None);
        }
        if let Some(why) = self.is_not_what_was_asked(ctx)? {
            return failed(ctx, link, request, why).await.map(|()| None);
        }
        let body = std::mem::take(&mut self.body);
        hosted::put(ctx, self.kind.clone(), body).await.map(Some)
    }

    fn is_not_what_was_asked(&self, ctx: &Ctx) -> Result<Option<String>, Error> {
        let len = self.carriage.len;
        if self.over {
            return Ok(Some(format!(
                "the relay's letter passed the {len} bytes the carriage asks"
            )));
        }
        if self.body.len() as u64 != len {
            return Err(program::wrong_state(format!(
                "request {} was cut at {} of {len} bytes, and is asked for again",
                self.request,
                self.body.len()
            )));
        }
        let framed = [blob::header(&self.kind, len).as_slice(), &self.body].concat();
        let is_the_one_asked = BlobId::Sha256(ctx.sha256(framed)) == self.carriage.blob;
        Ok((!is_the_one_asked).then(|| "the relay served bytes of another blob".to_owned()))
    }
}

/// A blob a letter brought and this node put: `received` is sent, and as it lands or is refused
/// the bundle is let go of.
struct Brought {
    bringing: Bringing,
    bundle: u64,
    received: Call,
}

impl Brought {
    async fn settled(self, ctx: &Ctx) -> Result<Option<BlobId>, Error> {
        let Bringing {
            request,
            kind,
            carriage,
            mut brought_once,
            ..
        } = self.bringing;
        let ended = match self.received.await {
            Ok(_) => Ok(Some(carriage.blob)),
            Err(refused) => match awaited(ctx, carriage.link, request)? {
                Some(_) => Err(refused),
                None => (hosted::release(ctx, self.bundle, kind).await).map(|()| None),
            },
        };
        brought_once.leave(ctx).await?;
        ended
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
    let takes_an_end = !ours.closed || placed::untold(ctx, &crosspond, link)?;
    if !takes_an_end {
        return Ok(false);
    }
    if let Some((_, rows)) = older::rows(op, ours.peer.unwrap_or_default()) {
        return news(ctx, link, &ours, &rows);
    }
    let takes_it = !ours.closed || matches!(op, Op::Header { .. });
    if !takes_it {
        return Ok(false);
    }
    Ok(match op {
        Op::Header { header, .. } => {
            let height = placed::proven_height(header)?;
            ours.header.is_none_or(|held| held < height)
        }
        Op::DeliverPictures { pictures, .. } => {
            let mut waited = false;
            for picture in pictures {
                waited |= placed::waits_for_picture(ctx, &crosspond, link, picture.account)?;
            }
            waited
        }
        Op::Recorded { version, .. } => placed::waits_for_record(ctx, &crosspond, link, *version)?,
        _ => true,
    })
}

fn news(ctx: &Ctx, link: LinkId, ours: &Link, rows: &Rows) -> Result<bool, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    for row in &rows.rows {
        let Some(place) = Place::of(&row.key) else {
            continue;
        };
        let takes_it = !ours.closed || place.of_an_end();
        if !takes_it {
            continue;
        }
        let news = match place {
            Place::Packet { seq, .. } => seq >= ours.next_in,
            Place::Settled { seq, .. } => placed::owes(ctx, &crosspond, link, seq)?,
            Place::Taken { .. } => {
                placed::reported(ctx, &crosspond, link)?.is_none_or(|(kept, _)| kept < rows.height)
            }
            Place::Reads => {
                let kept = placed::peer_reads(ctx, &crosspond, link)?;
                abi::open::read::<u8>(&row.value) > kept
            }
            Place::Meeting => {
                let kept = placed::meets(ctx, &crosspond, link)?;
                let said = abi::open::read::<Coordinators>(&row.value);
                said.map(|meeting| meeting.sequence) > kept.map(|meeting| meeting.sequence)
            }
            Place::Halos => {
                let halos: Vec<Relay> = abi::open::read(&row.value).unwrap_or_default();
                placed::relays_news(ctx, &crosspond, link, rows.height, &halos)?
            }
            Place::Closed { .. } => true,
            Place::Allows { .. } => {
                let said = abi::open::read(&row.value);
                placed::lets_news(ctx, &crosspond, link, rows.height, said.as_ref())?
            }
            Place::Spoken { role } => match abi::open::read::<Vec<Version>>(&row.value) {
                Some(versions) => {
                    placed::hears(ctx, &crosspond, link, &role, rows.height, &versions)?
                }
                None => false,
            },
            Place::Low { .. }
            | Place::Cards { .. }
            | Place::People { .. }
            | Place::Carriage { .. } => false,
        };
        if news {
            return Ok(true);
        }
    }
    Ok(false)
}
