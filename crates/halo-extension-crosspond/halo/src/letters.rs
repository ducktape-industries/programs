//! One-way letters between linked networks' relays: each end writes what the other lacks, by the
//! row it last proved of where it stands, finishes and never waits for an answer; a letter that
//! arrives is landed as this node, and what it wants goes back as a letter of this end's own.
use abi::BLOCK_BYTES;
use abi::prove::{Asked, Found};
use abi::role::halo::{Lock, StreamId};
use crosspond::placed;
use crosspond_contract::{
    Asking, Carriage, Letters as Formats, Link, LinkId, Op, READS_CARDS, Relay, Taken, Version,
    carriage_key, meeting_key, reads_key, taken_key,
};
use program::{Ctx, Error};

use crate::relay::{
    Trusting, acks, answered, carried, catch_up, delivery, our_link, pictures, prove, reach,
    relays_of, rotated, undialable, unsent,
};
use crate::served::{landable, names};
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
    let theirs = placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken);
    let wants = wanted(ctx, link, theirs.as_ref()).await?;
    let recording = recording(ctx, &crosspond, link)?;
    let asks = !wants.is_empty() || recording.is_some();
    if !asks && !owing(ctx, link, theirs.as_ref())? {
        return Ok(());
    }
    let collects = undialable(&placed::halos(ctx, &crosspond)?);
    let version = chosen(ctx, link)?;
    let meta = Meta::Message {
        link: peer,
        collects,
        version,
    };
    let Some(mut stream) = reach(ctx, &meta, relays).await? else {
        return Err(program::wrong_state(format!(
            "link {link}: the linked network names no relay to write to"
        )));
    };
    let unasked = Wants::default();
    let mut letters = owed(ctx, link, peer, ours, theirs.as_ref(), &unasked, &[]).await?;
    if !wants.is_empty() {
        letters.told.push(Letter::Wants(wants));
    }
    letters.told.extend(recording);
    letters.ride(ctx, peer, theirs.as_ref()).await?;
    write(ctx, &stream, &version, &letters.told).await?;
    letters.said(ctx, link).await?;
    if !collects {
        return Ok(());
    }
    take(ctx, &mut stream, link).await.map(drop)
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
    if !still(answered(ctx, link)?, taken).is_empty() {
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
    if !names(ctx, link, from)? {
        return hosted::finish(ctx, stream).await;
    }
    taking(ctx, stream, from, link, collects, version).await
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
            "link {link}: no letter format in common; the other end knows {theirs:02x?}"
        ))
    })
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

pub(crate) async fn taking(
    ctx: &Ctx,
    stream: StreamId,
    from: &[u8],
    link: LinkId,
    collects: bool,
    version: Version,
) -> Result<(), Error> {
    let name = format!("served/{link}").into_bytes();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return hosted::finish(ctx, stream).await;
    }
    let answered = if VERSIONS.contains(&version) {
        answer(ctx, Stream::new(stream), from, link, collects, version).await
    } else {
        unknown(ctx, stream, link).await
    };
    hosted::unlock(ctx, name).await?;
    answered
}

async fn answer(
    ctx: &Ctx,
    mut stream: Stream,
    from: &[u8],
    link: LinkId,
    collects: bool,
    version: Version,
) -> Result<(), Error> {
    let (theirs, wants, records) = take(ctx, &mut stream, link).await?;
    learned(ctx, link, version).await?;
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return hosted::finish(ctx, stream.id).await;
    };
    let crosspond = hosted::crosspond(ctx)?;
    let theirs = match theirs {
        Some(taken) => Some(taken),
        None => placed::reported(ctx, &crosspond, link)?.map(|(_, taken)| taken),
    };
    let mut letters = owed(ctx, link, peer, &ours, theirs.as_ref(), &wants, &records).await?;
    letters.told.extend(serve(ctx, link, from, &wants).await?);
    if letters.told.is_empty() {
        return hosted::finish(ctx, stream.id).await;
    }
    letters.ride(ctx, peer, theirs.as_ref()).await?;
    if collects {
        write(ctx, &stream, &version, &letters.told).await?;
        return letters.said(ctx, link).await;
    }
    hosted::finish(ctx, stream.id).await?;
    let relays = relays_of(ctx, link)?;
    let written_in = chosen(ctx, link)?;
    let meta = Meta::Message {
        link: peer,
        collects: undialable(&placed::halos(ctx, &crosspond)?),
        version: written_in,
    };
    let Some(back) = reach(ctx, &meta, &relays).await? else {
        return Err(program::wrong_state(format!(
            "link {link}: the linked network names no relay to write to"
        )));
    };
    write(ctx, &back, &written_in, &letters.told).await?;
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
    async fn ride(&mut self, ctx: &Ctx, peer: LinkId, theirs: Option<&Taken>) -> Result<(), Error> {
        let crosspond = hosted::crosspond(ctx)?;
        let held = theirs.and_then(|taken| taken.header);
        let mut rows = Vec::new();
        if let Some(level) = placed::reads(ctx, &crosspond)? {
            rows.push(asked(reads_key(), abi::encode(&level)));
        }
        if let Some(meeting) = placed::meeting(ctx, &crosspond)? {
            rows.push(asked(meeting_key(), abi::encode(&meeting)));
        }
        if rows.is_empty() {
            return Ok(());
        }
        let proof = prove(ctx, rows).await?;
        let header = carried(held, proof.height, proof.header);
        for found in proof.found {
            let Found::Written {
                value,
                proof: written,
            } = found
            else {
                continue;
            };
            let op = match abi::decode::<u8>(&value) {
                Ok(level) if value.len() == 1 => Op::PeerReads {
                    link: peer,
                    height: proof.height,
                    header: header.clone(),
                    level,
                    proof: written,
                },
                _ => Op::Meets {
                    link: peer,
                    height: proof.height,
                    header: header.clone(),
                    meeting: abi::decode(&value).map_err(program::kernel::error_from)?,
                    proof: written,
                },
            };
            self.told.push(Letter::Land(Box::new(op)));
        }
        Ok(())
    }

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

async fn owed(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    theirs: Option<&Taken>,
    wants: &Wants,
    records: &[(String, Version)],
) -> Result<Letters, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let held = theirs.and_then(|taken| taken.header);
    let mut due = Vec::new();
    let mut written = None;
    let wrote = placed::written(ctx, &crosspond, link)?;
    if let Some(mine) = placed::taken(ctx, &crosspond, link)?
        && reports(theirs, &mine, wrote)
        && let Some(op) = reported(ctx, link, peer, held, &mine).await?
    {
        if let Op::Reported { taken, .. } = &op {
            written = Some(taken.reported);
        }
        due.push(op);
    }
    let mut spoken = Vec::new();
    if let Some(taken) = theirs {
        let reads_cards =
            placed::peer_reads(ctx, &crosspond, link)?.is_some_and(|level| level >= READS_CARDS);
        let unsent = unsent(ctx, link, taken.next_in)?;
        due.extend(delivery(ctx, link, peer, ours, held, unsent, reads_cards).await?);
        let still = still(answered(ctx, link)?, taken);
        due.extend(acks(ctx, link, peer, ours, held, still).await?);
        for role in placed::spoken_roles(ctx, &crosspond)? {
            let versions = placed::spoken(ctx, &crosspond, &role)?.unwrap_or_default();
            let asked_for = wants.hearing.contains(&role);
            if !asked_for && versions == placed::said(ctx, &crosspond, link, &role)? {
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
    let mut told: Vec<Letter> = Vec::new();
    if let Some(taken) = theirs {
        let mut trusting = Trusting::reported(taken);
        if due.iter().any(|op| rotated(op, &trusting)) {
            let mut headers: Vec<Op> = Vec::new();
            let page =
                async |_: &mut Vec<Op>, after: Option<u64>| hosted::changes(ctx, after).await;
            let header = async |headers: &mut Vec<Op>, header| {
                headers.push(Op::Header { link: peer, header });
                Ok(())
            };
            catch_up(&mut headers, &mut trusting, page, header).await?;
            told.extend(headers.into_iter().map(|op| Letter::Land(Box::new(op))));
        }
    }
    if !wants.hearing.is_empty() {
        let kept = placed::spoken_roles(ctx, &crosspond)?;
        told.extend(speaks_none(&wants.hearing, &kept));
    }
    for (role, version) in records {
        match speech::record(ctx, &crosspond, role, *version).await? {
            Some(record) => due.push(Op::Recorded {
                link: peer,
                version: *version,
                record,
            }),
            None => told.push(Letter::Unrecorded { version: *version }),
        }
    }
    told.extend(due.into_iter().map(|op| Letter::Land(Box::new(op))));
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

pub fn still(answered: Vec<u64>, theirs: &Taken) -> Vec<u64> {
    answered
        .into_iter()
        .filter(|seq| *seq >= theirs.low_out)
        .collect()
}

async fn reported(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    held: Option<u64>,
    mine: &Taken,
) -> Result<Option<Op>, Error> {
    let mut proof = prove(ctx, vec![asked(taken_key(link), abi::encode(mine))]).await?;
    let Some(Found::Written {
        value,
        proof: written,
    }) = proof.found.pop()
    else {
        return Ok(None);
    };
    let taken = abi::decode(&value).map_err(program::kernel::error_from)?;
    Ok(Some(Op::Reported {
        link: peer,
        height: proof.height,
        header: carried(held, proof.height, proof.header),
        taken,
        proof: written,
    }))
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

async fn wanted(ctx: &Ctx, link: LinkId, theirs: Option<&Taken>) -> Result<Wants, Error> {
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
        let elsewhere = carriage.link != link;
        let brought = ctx
            .blob_stat(carriage.blob)
            .is_some_and(|blob| blob.len == carriage.len);
        if elsewhere || brought {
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

async fn take(
    ctx: &Ctx,
    stream: &mut Stream,
    link: LinkId,
) -> Result<(Option<Taken>, Wants, Vec<(String, Version)>), Error> {
    let mut theirs = None;
    let mut wants = Wants::default();
    let mut records = Vec::new();
    let mut bringing: Option<Bringing> = None;
    while let Some(letter) = stream.next::<Letter>(ctx).await? {
        match letter {
            Letter::Land(op) => {
                if let Op::Reported { taken, .. } = op.as_ref() {
                    theirs = Some(taken.clone());
                }
                land_new(ctx, link, *op).await?;
            }
            Letter::Wants(asked) => wants = asked,
            Letter::Unspoken { role } => hosted::submit(ctx, &Op::Unspoken { link, role }).await?,
            Letter::Records(wanted) => records = wanted,
            Letter::Unrecorded { version } => {
                hosted::submit(ctx, &Op::Unrecorded { link, version }).await?;
            }
            Letter::Unserved { request, why } => {
                hosted::submit(ctx, &Op::Failed { request, why }).await?;
            }
            Letter::Blob { request, kind, .. } => {
                if let Some(done) = bringing.take() {
                    done.end(ctx).await?;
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
        done.end(ctx).await?;
    }
    records.truncate(usize::try_from(crosspond_contract::MAX_PAGE).unwrap_or(usize::MAX));
    Ok((theirs, wants, records))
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

    async fn end(self, ctx: &Ctx) -> Result<(), Error> {
        let name = format!("carriage/{}", self.request).into_bytes();
        let ended = self.ended(ctx).await;
        hosted::unlock(ctx, name).await?;
        hosted::submit(ctx, &ended).await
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

async fn land_new(ctx: &Ctx, link: LinkId, op: Op) -> Result<(), Error> {
    if !landable(&op, link) {
        return Err(program::unauthorized(
            "a linked network's letter lands its own headers, deliveries, pictures, acks, reads, meetings, standing, what it speaks and the records asked of it, and nothing else",
        ));
    }
    if fresh(ctx, link, &op)? {
        hosted::submit(ctx, &op).await?;
    }
    Ok(())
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
