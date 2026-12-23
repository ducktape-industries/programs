//! What this end owes the other end of a link, read from its own rows, and the letter that tells it:
//! each row proven under the newest close and only what that close held counted as told, so no halo
//! writes the same letter twice in an epoch of this network.
use abi::prove::Found;
use abi::role::halo::Lock;
use abi::{AccountNumber, BlobId};
use crosspond::placed::{self, Answered};
use crosspond_contract::{
    Asking, Carriage, Link, LinkId, Op, Packet, READS_CARDS, StandingRow, StateProof, Stood, Taken,
    Version, carriage_key, halos_key, meeting_key, reads_key, spoken_key, taken_key,
};
use program::{Ctx, Error};

use crate::letters::{says_a_letter_once, tells_a_standing, trusted};
use crate::relay::{Row, acks, answered, carried, delivery, prove, unsent};
use crate::wire::{Letter, Speech, Told, Wants};
use crate::{carried as speech, hosted};

#[derive(Default)]
pub(crate) struct Owed {
    format: Version,
    theirs: Option<Taken>,
    standing: Option<Taken>,
    answers_a_repeat: bool,
    packets: Vec<Packet>,
    acks: Vec<Answered>,
    roles: Vec<(String, u64)>,
    pub(crate) wanted: Wanted,
    pub(crate) records: Vec<(String, Version)>,
}

#[derive(Default)]
pub(crate) struct Wanted {
    pub(crate) pictures: Vec<(AccountNumber, BlobId)>,
    pub(crate) hearing: Vec<String>,
    pub(crate) carriages: Vec<(u64, Carriage)>,
}

#[derive(Default)]
pub(crate) struct Letters {
    pub(crate) due: Vec<Op>,
    pub(crate) after: Vec<Letter>,
    standing: Option<Op>,
    counted: Option<([u8; 32], Option<Stood>)>,
    answers_a_repeat: bool,
}

impl Owed {
    pub(crate) fn of(
        ctx: &Ctx,
        link: LinkId,
        theirs: Option<&Taken>,
        version: &Version,
    ) -> Result<Owed, Error> {
        let crosspond = hosted::crosspond(ctx)?;
        let repeated = placed::repeated(ctx, &crosspond, link)?;
        let mut owed = Owed {
            format: *version,
            theirs: theirs.cloned(),
            answers_a_repeat: repeated && !says_a_letter_once(version),
            ..Owed::default()
        };
        if let Some(mine) = placed::taken(ctx, &crosspond, link)? {
            let since = placed::since(ctx, &crosspond, link, &mine)?;
            let written = placed::written(ctx, &crosspond, link)?;
            let owes = owed.answers_a_repeat || reports(theirs, &mine, since, written);
            owed.roles = unheard_roles(ctx, &crosspond, theirs, &mine)?;
            owed.standing = owes.then_some(mine);
        }
        let Some(taken) = theirs else {
            return Ok(owed);
        };
        owed.packets = unsent(ctx, link, taken.next_in)?;
        owed.acks = still(answered(ctx, link)?, taken);
        Ok(owed)
    }

    pub(crate) fn is_empty(&self) -> bool {
        let wanted = &self.wanted;
        let empty = [
            self.standing.is_none(),
            self.packets.is_empty(),
            self.acks.is_empty(),
            self.roles.is_empty(),
            wanted.pictures.is_empty(),
            wanted.hearing.is_empty(),
            wanted.carriages.is_empty(),
            self.records.is_empty(),
        ];
        !empty.contains(&false)
    }

    fn letter(&self, ctx: &Ctx) -> [u8; 32] {
        let theirs = self.theirs.as_ref().map(|taken| taken.at);
        let standing = self.standing.as_ref().map(|mine| (mine.at, mine.reported));
        let packets: Vec<u64> = self.packets.iter().map(|packet| packet.seq).collect();
        let acks: Vec<u64> = self.acks.iter().map(|ack| ack.seq).collect();
        let carriages = self.wanted.carriages.iter();
        let carriages: Vec<u64> = carriages.map(|(request, _)| *request).collect();
        let told = (
            self.format,
            theirs,
            standing,
            packets,
            acks,
            &self.roles,
            &self.wanted.pictures,
            &self.wanted.hearing,
            carriages,
            &self.records,
        );
        ctx.sha256(abi::encode(&told))
    }

    pub(crate) fn told_already(
        &self,
        ctx: &Ctx,
        crosspond: &str,
        link: LinkId,
    ) -> Result<bool, Error> {
        match self.answers_a_repeat {
            true => Ok(false),
            false => placed::written_this_epoch(ctx, crosspond, link, &self.letter(ctx)),
        }
    }

    pub(crate) async fn proven(
        mut self,
        ctx: &Ctx,
        link: LinkId,
        peer: LinkId,
        ours: &Link,
    ) -> Result<Letters, Error> {
        let theirs = self.theirs.clone();
        let held = theirs.as_ref().and_then(|taken| taken.header);
        let mut letters = Letters::default();
        let standing = match self.standing.take() {
            Some(_) => self.stood(ctx, link, peer).await?,
            None => None,
        };
        if let Some(Standing { first, last, mine }) = standing {
            letters.due.extend(first);
            letters.standing = Some(last);
            letters.answers_a_repeat = self.answers_a_repeat;
            self.standing = Some(mine);
        }
        let packets = self.packets.clone();
        let delivery = delivery(ctx, link, peer, ours, held, packets).await?;
        if let Some(unheld) = delivery.unheld {
            self.packets.retain(|packet| packet.seq < unheld);
        }
        letters.due.extend(delivery.op);
        let acks = acks(ctx, link, peer, ours, held, &self.acks).await?;
        self.acks.retain(|ack| acks.seqs.contains(&ack.seq));
        letters.due.extend(acks.ops);
        let told = self.standing.as_ref().map(|mine| mine.at);
        for (role, at) in std::mem::take(&mut self.roles) {
            let told_with_it = told.is_some_and(|told| at <= told);
            if !told_with_it {
                continue;
            }
            if let Some(op) = heard(ctx, peer, held, &role).await? {
                letters.due.push(op);
                self.roles.push((role, at));
            }
        }
        let carriages = asking(ctx, held, &self.wanted.carriages).await?;
        let asked = |request| carriages.iter().any(|asking| asking.request == request);
        self.wanted.carriages.retain(|(request, _)| asked(*request));
        let wants = Wants {
            pictures: self.wanted.pictures.clone(),
            hearing: self.wanted.hearing.clone(),
            carriages,
        };
        if !wants.is_empty() {
            letters.after.push(Letter::Wants(wants));
        }
        if !self.records.is_empty() {
            letters.after.push(Letter::Records(self.records.clone()));
        }
        if !self.is_empty() {
            let stood = self.standing.as_ref().map(|mine| Stood {
                at: mine.at,
                reported: mine.reported,
            });
            letters.counted = Some((self.letter(ctx), stood));
        }
        Ok(letters)
    }

    async fn stood(
        &self,
        ctx: &Ctx,
        link: LinkId,
        peer: LinkId,
    ) -> Result<Option<Standing>, Error> {
        let crosspond = hosted::crosspond(ctx)?;
        let theirs = self.theirs.as_ref();
        let held = theirs.and_then(|taken| taken.header);
        let Some((last, mine)) = reported(ctx, link, peer, held).await? else {
            return Ok(None);
        };
        let since = placed::since(ctx, &crosspond, link, &mine)?.min(mine.at);
        let written = placed::written(ctx, &crosspond, link)?;
        let owes = self.answers_a_repeat || reports(theirs, &mine, since, written);
        if !owes {
            return Ok(None);
        }
        let from = placed::stands(ctx, &crosspond, link)?;
        let tells = tells_a_standing(&self.format) && told_anew(theirs, from);
        let first = match tells {
            true => stands(ctx, peer, held, from).await?,
            false => None,
        };
        let waits_for_its_close = tells && first.is_none();
        let standing = Standing { first, last, mine };
        Ok((!waits_for_its_close).then_some(standing))
    }
}

impl Letters {
    pub(crate) fn nothing_new(
        &self,
        ctx: &Ctx,
        crosspond: &str,
        link: LinkId,
    ) -> Result<bool, Error> {
        if self.answers_a_repeat {
            return Ok(false);
        }
        match &self.counted {
            Some((letter, _)) => placed::written_this_epoch(ctx, crosspond, link, letter),
            None => Ok(true),
        }
    }

    pub(crate) fn stands(&self) -> bool {
        self.standing.is_some()
    }

    pub(crate) fn says(&self, role: &str) -> bool {
        let of = |op: &Op| matches!(op, Op::Heard { role: said, .. } if said == role);
        self.due.iter().any(of)
    }

    pub(crate) async fn told(
        &mut self,
        ctx: &Ctx,
        peer: LinkId,
        theirs: Option<&Taken>,
    ) -> Result<Vec<Letter>, Error> {
        let mut due = std::mem::take(&mut self.due);
        due.extend(self.standing.take());
        let mut told = trusted(ctx, peer, theirs, &due).await?;
        told.extend(due.into_iter().map(|op| Letter::Land(Box::new(op))));
        told.append(&mut self.after);
        Ok(told)
    }

    pub(crate) async fn wrote(self, ctx: &Ctx, link: LinkId) -> Result<(), Error> {
        if let Some((letter, stood)) = self.counted {
            let wrote = Op::Wrote {
                link,
                letter,
                stood,
            };
            hosted::submit(ctx, &wrote).await?;
        }
        Ok(())
    }
}

struct Standing {
    first: Option<Op>,
    last: Op,
    mine: Taken,
}

fn unheard_roles(
    ctx: &Ctx,
    crosspond: &str,
    theirs: Option<&Taken>,
    mine: &Taken,
) -> Result<Vec<(String, u64)>, Error> {
    let mut unheard = Vec::new();
    for role in placed::spoken_roles(ctx, crosspond)? {
        let Some(at) = placed::written_at(ctx, crosspond, &spoken_key(&role))? else {
            continue;
        };
        let told_by_mine = at <= mine.at;
        let owed = told_by_mine && placed::behind(theirs, at);
        if owed {
            unheard.push((role, at));
        }
    }
    Ok(unheard)
}

pub fn told_anew(theirs: Option<&Taken>, from: Option<u64>) -> bool {
    theirs.is_none_or(|taken| taken.reported < from)
}

pub fn reports(
    theirs: Option<&Taken>,
    mine: &Taken,
    since: u64,
    written: Option<Option<u64>>,
) -> bool {
    placed::behind(theirs, since) || written != Some(mine.reported)
}

pub fn still(mut answered: Vec<Answered>, theirs: &Taken) -> Vec<Answered> {
    let lacks_the_lowest = answered.iter().any(|ack| ack.seq == theirs.low_out);
    answered.retain(|ack| {
        let after_its_last_word = ack.at.is_none_or(|at| theirs.reported < Some(at));
        ack.seq >= theirs.low_out && (lacks_the_lowest || after_its_last_word)
    });
    answered
}

async fn reported(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    held: Option<u64>,
) -> Result<Option<(Op, Taken)>, Error> {
    let said = placed::taken(ctx, &hosted::crosspond(ctx)?, link)?.map(|mine| mine.at);
    let row = Row::newest(taken_key(link)).since(said);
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

pub(crate) async fn stands(
    ctx: &Ctx,
    peer: LinkId,
    held: Option<u64>,
    from: Option<u64>,
) -> Result<Option<Op>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut keys = Vec::new();
    let mut rows = Vec::new();
    let mut row = |key: Vec<u8>, value: Vec<u8>| {
        keys.push(key.clone());
        rows.push(Row::holding(key, value).since(from));
    };
    if let Some(level) = placed::reads(ctx, &crosspond)? {
        row(reads_key(), abi::encode(&level));
    }
    if let Some(meeting) = placed::meeting(ctx, &crosspond)? {
        row(meeting_key(), abi::encode(&meeting));
    }
    let halos = placed::halos(ctx, &crosspond)?;
    if !halos.is_empty() {
        row(halos_key(), abi::encode(&halos));
    }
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

pub(crate) async fn heard(
    ctx: &Ctx,
    peer: LinkId,
    held: Option<u64>,
    role: &str,
) -> Result<Option<Op>, Error> {
    let Told::Spoken(Some(speech)) = speech::spoken(ctx, role).await? else {
        return Ok(None);
    };
    let Speech {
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

pub(crate) async fn wanted(ctx: &Ctx, link: LinkId) -> Result<Wanted, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut wanted = Wanted::default();
    let reads_cards =
        placed::peer_reads(ctx, &crosspond, link)?.is_some_and(|level| level >= READS_CARDS);
    if reads_cards {
        (wanted.pictures, _) = placed::waiting(ctx, &crosspond, link, None)?;
    }
    wanted.hearing = placed::hearing(ctx, &crosspond, link)?;
    let key = hosted::placement(ctx).await?.node;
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
        wanted.carriages.push((request, carriage));
    }
    Ok(wanted)
}

pub(crate) async fn asking(
    ctx: &Ctx,
    held: Option<u64>,
    carriages: &[(u64, Carriage)],
) -> Result<Vec<Asking>, Error> {
    if carriages.is_empty() {
        return Ok(Vec::new());
    }
    let rows = carriages
        .iter()
        .map(|(request, carriage)| Row::holding(carriage_key(*request), abi::encode(carriage)))
        .collect();
    let proof = prove(ctx, rows).await?;
    let header = carried(held, proof.height, proof.header);
    let mut asking = Vec::new();
    for ((request, carriage), found) in carriages.iter().zip(proof.found) {
        if let Found::Written { proof: written, .. } = found {
            asking.push(Asking {
                request: *request,
                carriage: carriage.clone(),
                height: proof.height,
                header: header.clone(),
                proof: written,
            });
        }
    }
    Ok(asking)
}
