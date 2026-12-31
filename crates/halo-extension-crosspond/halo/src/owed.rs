//! What this end owes the other end of a link, read from its own rows, and the letter that tells it:
//! each row proven under the newest close and only what that close held counted as told, so no halo
//! writes the same letter twice in an epoch of this network.
use abi::{AccountNumber, BlobId, NetworkId};
use crosspond::placed::{self, Answered};
use crosspond::walk::Sought;
use crosspond_contract::{
    Carriage, Link, LinkId, Op, Packet, Place, READS_CARDS, Row, Rows, Stood, Taken, Version,
    allows_key, carriage_key, halos_key, meeting_key, reads_key, spoken_key, taken_key,
};
use program::{Ctx, Error};

use crate::hosted;
use crate::letters::{Hold, says_a_letter_once, tells_a_standing, trusted, wanting};
use crate::relay::{Owing, acks, answered, delivery, our_link, proven, unsent};
use crate::wire::{Letter, Wants};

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
    pub(crate) carriages: Vec<u64>,
    pub(crate) one_is_coming: bool,
}

#[derive(Default)]
pub(crate) struct Letters {
    pub(crate) due: Vec<Rows>,
    pub(crate) pictures: Vec<Op>,
    pub(crate) after: Vec<Letter>,
    pub(crate) unsaid: Vec<String>,
    standing: Option<Rows>,
    counted: Option<Counted>,
    answers_a_repeat: bool,
}

/// What a letter counts as told, this halo's to say from when it is claimed until it is recorded.
pub(crate) struct Counted {
    letter: [u8; 32],
    stood: Option<Stood>,
    hold: Hold,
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
        let told = (
            self.format,
            theirs,
            standing,
            packets,
            acks,
            &self.roles,
            &self.wanted.pictures,
            &self.wanted.hearing,
            &self.wanted.carriages,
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
        ours: &Link,
    ) -> Result<Letters, Error> {
        let held = self.theirs.as_ref().and_then(|taken| taken.header);
        let mut letters = Letters::default();
        let standing = match self.standing.take() {
            Some(said) => self.stood(ctx, link, said.at).await?,
            None => None,
        };
        if let Some(Standing { first, last, mine }) = standing {
            letters.due.extend(first);
            letters.standing = Some(last);
            letters.answers_a_repeat = self.answers_a_repeat;
            self.standing = Some(mine);
        }
        let owing = Owing {
            link,
            network: &ours.name,
            held,
        };
        let delivery = delivery(ctx, &owing, &self.packets).await?;
        if let Some(unheld) = delivery.unheld {
            self.packets.retain(|packet| packet.seq < unheld);
        }
        letters.due.extend(delivery.rows);
        let acks = acks(ctx, &owing, &self.acks).await?;
        self.acks.retain(|ack| acks.seqs.contains(&ack.seq));
        letters.due.extend(acks.rows);
        let told = self.standing.as_ref().map(|mine| mine.at);
        for (role, at) in std::mem::take(&mut self.roles) {
            let told_with_it = told.is_some_and(|told| at <= told);
            if !told_with_it {
                continue;
            }
            if let Some(rows) = heard(ctx, held, &role).await? {
                letters.due.push(rows);
                self.roles.push((role, at));
            }
        }
        let blobs = asking(ctx, held, &self.wanted.carriages).await?;
        let asked: Vec<u64> = blobs.iter().filter_map(blob_asked).collect();
        self.wanted
            .carriages
            .retain(|request| asked.contains(request));
        let wants = Wants {
            pictures: self.wanted.pictures.clone(),
            hearing: self.wanted.hearing.clone(),
            carriages: Vec::new(),
        };
        (letters.after, letters.unsaid) = wanting(&self.format, wants, blobs);
        if !self.records.is_empty() {
            letters.after.push(Letter::Records(self.records.clone()));
        }
        if !self.is_empty() {
            let stood = self.standing.as_ref().map(|mine| Stood {
                at: mine.at,
                reported: mine.reported,
            });
            letters.counted = Some(Counted::of(link, self.letter(ctx), stood));
        }
        Ok(letters)
    }

    async fn stood(&self, ctx: &Ctx, link: LinkId, said: u64) -> Result<Option<Standing>, Error> {
        let crosspond = hosted::crosspond(ctx)?;
        let theirs = self.theirs.as_ref();
        let held = theirs.and_then(|taken| taken.header);
        let row = Sought::newest(taken_key(link)).since(Some(said));
        let last = proven(ctx, held, vec![row]).await?;
        let Some(mine) = reported(&last) else {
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
            true => stands(ctx, held, from, Some(our_link(ctx, link)?.network)).await?,
            false => None,
        };
        let waits_for_its_close = tells && first.is_none();
        let standing = Standing { first, last, mine };
        Ok((!waits_for_its_close).then_some(standing))
    }
}

impl Letters {
    pub(crate) async fn claimed(
        &mut self,
        ctx: &Ctx,
        crosspond: &str,
        link: LinkId,
    ) -> Result<Option<Counted>, Error> {
        let Some(mut counted) = self.counted.take() else {
            return Ok(None);
        };
        if !counted.hold.take(ctx).await? {
            return Ok(None);
        }
        let told = !self.answers_a_repeat
            && placed::written_this_epoch(ctx, crosspond, link, &counted.letter)?;
        if told {
            counted.let_go(ctx).await?;
            return Ok(None);
        }
        Ok(Some(counted))
    }

    pub(crate) fn stands(&self) -> bool {
        self.standing.is_some()
    }

    pub(crate) fn says(&self, role: &str) -> bool {
        let of = |row: &Row| match Place::of(&row.key) {
            Some(Place::Spoken { role: said }) => said == role,
            _ => false,
        };
        self.due.iter().flat_map(|rows| &rows.rows).any(of)
    }

    pub(crate) async fn told(
        &mut self,
        ctx: &Ctx,
        peer: LinkId,
        theirs: Option<&Taken>,
    ) -> Result<Vec<Letter>, Error> {
        let due = std::mem::take(&mut self.due);
        let standing = self.standing.take();
        let asks = self.after.iter().flat_map(|letter| match letter {
            Letter::Carries(asks) => asks.as_slice(),
            _ => &[],
        });
        let proven = due.iter().chain(&standing).chain(asks);
        let mut told = trusted(ctx, peer, theirs, proven).await?;
        let rows = |rows| Letter::rows(peer, rows);
        told.extend(due.into_iter().map(rows));
        told.extend(self.pictures.drain(..).map(Letter::land));
        told.extend(standing.map(rows));
        told.append(&mut self.after);
        Ok(told)
    }
}

impl Counted {
    fn of(link: LinkId, letter: [u8; 32], stood: Option<Stood>) -> Counted {
        let name = [format!("saying/{link}/").as_bytes(), &letter].concat();
        Counted {
            letter,
            stood,
            hold: Hold::on(name),
        }
    }

    pub(crate) async fn let_go(mut self, ctx: &Ctx) -> Result<(), Error> {
        self.hold.leave(ctx).await
    }

    pub(crate) async fn recorded(self, ctx: &Ctx, link: LinkId) -> Result<(), Error> {
        let Counted {
            letter,
            stood,
            mut hold,
        } = self;
        let wrote = Op::Wrote {
            link,
            letter,
            stood,
        };
        let landed = hosted::land(ctx, &wrote).await;
        hold.leave(ctx).await?;
        landed
    }
}

struct Standing {
    first: Option<Rows>,
    last: Rows,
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

pub fn reported(rows: &Rows) -> Option<Taken> {
    let taken = |row: &&Row| matches!(Place::of(&row.key), Some(Place::Taken { .. }));
    abi::open::read(&rows.rows.iter().find(taken)?.value)
}

/// How this network stands, as the other end of a link is told it anew, with what it lets the network
/// `lets` use.
pub(crate) async fn stands(
    ctx: &Ctx,
    held: Option<u64>,
    from: Option<u64>,
    lets: Option<NetworkId>,
) -> Result<Option<Rows>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut keys = vec![reads_key(), meeting_key()];
    keys.extend(lets.as_ref().map(allows_key));
    if !placed::halos(ctx, &crosspond)?.is_empty() {
        keys.push(halos_key());
    }
    let mut rows = Vec::new();
    for key in keys {
        let stood = placed::row(ctx, &crosspond, key.clone())?;
        let since = from.max(placed::written_at(ctx, &crosspond, &key)?);
        rows.extend(stood.map(|value| Sought::holding(key, value).since(since)));
    }
    let told = rows.len();
    let proven = proven(ctx, held, rows).await?;
    let whole = proven.rows.len() == told;
    Ok(whole.then_some(proven))
}

pub(crate) async fn heard(ctx: &Ctx, held: Option<u64>, role: &str) -> Result<Option<Rows>, Error> {
    let key = spoken_key(role);
    let Some(stood) = placed::row(ctx, &hosted::crosspond(ctx)?, key.clone())? else {
        return Ok(None);
    };
    let spoken = proven(ctx, held, vec![Sought::holding(key, stood)]).await?;
    Ok((!spoken.rows.is_empty()).then_some(spoken))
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
    let claimed = claimed(ctx, link).await?;
    wanted.one_is_coming = one_is_coming(ctx, claimed.iter().map(|(request, _)| *request)).await?;
    if wanted.one_is_coming {
        return Ok(wanted);
    }
    for (request, carriage) in claimed {
        if !hosted::holds(ctx, &carriage).await? {
            wanted.carriages.push(request);
        }
    }
    Ok(wanted)
}

async fn claimed(ctx: &Ctx, link: LinkId) -> Result<Vec<(u64, Carriage)>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let key = hosted::placement(ctx).await?.node;
    let mut claimed = Vec::new();
    for request in placed::claims(ctx, &crosspond, &key)? {
        let carriage = placed::carriage(ctx, &crosspond, request)?;
        let over_it = carriage.filter(|carriage| carriage.link == link);
        claimed.extend(over_it.map(|carriage| (request, carriage)));
    }
    Ok(claimed)
}

pub(crate) async fn another_letter_brings(
    ctx: &Ctx,
    link: LinkId,
    ours: Option<u64>,
) -> Result<bool, Error> {
    let claimed = claimed(ctx, link).await?;
    let requests = claimed.iter().map(|(request, _)| *request);
    one_is_coming(ctx, requests.filter(|request| ours != Some(*request))).await
}

async fn one_is_coming(ctx: &Ctx, requests: impl Iterator<Item = u64>) -> Result<bool, Error> {
    for request in requests {
        if another_run_holds(ctx, coming(request)).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn another_run_holds(ctx: &Ctx, mut hold: Hold) -> Result<bool, Error> {
    let free = hold.take(ctx).await?;
    hold.leave(ctx).await?;
    Ok(!free)
}

pub(crate) fn coming(request: u64) -> Hold {
    Hold::on(format!("coming/{request}"))
}

pub(crate) fn bringing(request: u64) -> Hold {
    Hold::on(format!("bringing/{request}"))
}

pub(crate) fn blob_asked(rows: &Rows) -> Option<u64> {
    let request = |row: &Row| match Place::of(&row.key) {
        Some(Place::Carriage { request }) => Some(request),
        _ => None,
    };
    rows.rows.iter().find_map(request)
}

pub(crate) fn asks_anything(ctx: &Ctx, crosspond: &str, link: LinkId) -> Result<bool, Error> {
    let hears = !placed::hearing(ctx, crosspond, link)?.is_empty();
    let records = !placed::recording(ctx, crosspond, link)?.is_empty();
    if hears || records {
        return Ok(true);
    }
    for halo in placed::named(ctx, crosspond)? {
        for request in placed::claims(ctx, crosspond, &halo.key)? {
            let carriage = placed::carriage(ctx, crosspond, request)?;
            if carriage.is_some_and(|carriage| carriage.link == link) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(crate) async fn asking(
    ctx: &Ctx,
    held: Option<u64>,
    requests: &[u64],
) -> Result<Vec<Rows>, Error> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let crosspond = hosted::crosspond(ctx)?;
    let mut rows = Vec::new();
    for request in requests {
        let key = carriage_key(*request);
        let stood = placed::row(ctx, &crosspond, key.clone())?;
        rows.extend(stood.map(|value| Sought::holding(key, value)));
    }
    let Rows {
        height,
        header,
        rows,
    } = proven(ctx, held, rows).await?;
    let alone = |row| Rows {
        height,
        header: header.clone(),
        rows: vec![row],
    };
    Ok(rows.into_iter().map(alone).collect())
}
