//! The near end: every link's relays and the coordinators they meet at kept on the lane, and for
//! each link, once what moved it is provable and one run at a time until it owes nothing or can but
//! wait for the other end, a letter of what that end lacks (`letters`); one without a peer looks for it
//! (`pairing`). Their proofs and ops.
use std::pin::Pin;

use abi::prove::{Change, Changes, Found, Prove};
use abi::role::halo::Lock;
use abi::{AccountNumber, BlobId};
use crosspond::placed::{self, Answered};
use crosspond::walk::{Sought, Walked, walk};
use crosspond_contract::{
    Header, Link, LinkId, Op, Packet, Picture, Place, READS_CARDS, Relay, Row, Rows, Stage, Taken,
    Way, cards_key, commitment_key, low_key, max_landing, max_packet, people_key, settled_key,
};
use program::awaiting::all;
use program::log::Text;
use program::{Ctx, Error, code};

use crate::owed::Counted;
use crate::wire::{Failed, Meta, Stream};
use crate::{follows, hosted, letters, pairing};

pub(crate) struct Proof {
    pub(crate) height: u64,
    pub(crate) header: Header,
    pub(crate) found: Vec<Found>,
}

pub(crate) async fn links(ctx: &Ctx) -> Result<(), Error> {
    match hosted::named(ctx).await? {
        true => hosted::alone(ctx, "network", every_link(ctx)).await,
        false => Ok(()),
    }
}

async fn every_link(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let live = placed::live_links(ctx, &crosspond)?;
    follows::links(ctx, &live).await?;
    keep(ctx, &crosspond, &live).await
}

/// Goes on with each link of a follow that one of the moved rows concerns, side by side.
pub(crate) async fn moved(
    ctx: &Ctx,
    follow: u32,
    rows: &[&[u8]],
    height: u64,
) -> Result<(), Error> {
    let live = placed::live_links(ctx, &hosted::crosspond(ctx)?)?;
    let of_it = follows::links_of(follow, live).into_iter();
    let concerned = of_it.filter(|link| placed::concerns(*link, rows));
    let runs = all(concerned.map(|id| link(ctx, id, height))).await;
    runs.into_iter().collect()
}

async fn link(ctx: &Ctx, link: LinkId, height: u64) -> Result<(), Error> {
    let is_reached_by_us = !relays_of(ctx, link)?.is_empty() && hosted::named(ctx).await?;
    if !is_reached_by_us {
        return Ok(());
    }
    let _ = hosted::proves_from(ctx, height).await;
    alone(ctx, link, &relays_of(ctx, link)?).await
}

pub(crate) type Run<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>;

pub(crate) enum Went {
    Through,
    Said,
    Wrote {
        counted: Counted,
        unsaid: Option<String>,
    },
    /// This network's own next block brings it on.
    Nowhere,
    /// The other end was told all it is owed, and what it says to that moves a row this link's follow
    /// hears.
    Told,
    /// Nothing here can bring it about: the other end's own word moves a row this link's follow hears.
    Waits(String),
    Ended,
}

fn waits_on_the_other_end(went: &Result<Went, Failed>) -> bool {
    matches!(
        went,
        Ok(Went::Told | Went::Waits(_)) | Err(Failed::Theirs(_) | Failed::Away(_))
    )
}

pub(crate) async fn alone(ctx: &Ctx, link: LinkId, relays: &[Relay]) -> Result<(), Error> {
    let name = format!("relay/{link}").into_bytes();
    let owes = || {
        hosted::not_yet(format!(
            "link {link} still owes the other end or waits on it"
        ))
    };
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return match is_left_to_the_next_look(ctx, link).await? {
            true => Ok(()),
            false => Err(owes()),
        };
    }
    let went = relay(ctx, link, relays).await;
    says(ctx, link, &went);
    let over = matches!(went, Ok(Went::Through | Went::Ended));
    let waits = waits_on_the_other_end(&went);
    let (kept, counted) = match went {
        Ok(Went::Through | Went::Said) => (stuck(ctx, link, Way::Writing, None).await, None),
        Ok(Went::Wrote { counted, unsaid }) => {
            let kept = stuck(ctx, link, Way::Writing, unsaid).await;
            (kept, Some(counted))
        }
        Ok(Went::Waits(why)) => (stuck(ctx, link, Way::Writing, Some(why)).await, None),
        Ok(Went::Nowhere | Went::Told | Went::Ended) => (Ok(()), None),
        Err(Failed::Ours(error) | Failed::Theirs(error)) => {
            let kept = stuck(ctx, link, Way::Writing, Some(error.message)).await;
            (kept, None)
        }
        Err(Failed::Away(error)) => {
            let kept = stuck(ctx, link, Way::Away, Some(error.message)).await;
            (kept, None)
        }
    };
    hosted::unlock(ctx, name).await?;
    if let Some(counted) = counted {
        counted.recorded(ctx, link).await?;
    }
    kept?;
    let settled = match waits {
        true => placed::looked_at_again(ctx, &hosted::crosspond(ctx)?, link)?,
        false => over,
    };
    match settled {
        true => Ok(()),
        false => Err(owes()),
    }
}

fn says(ctx: &Ctx, link: LinkId, went: &Result<Went, Failed>) {
    let (said, code) = match went {
        Ok(Went::Through) => ("the other end lacks nothing", None),
        Ok(Went::Said) => ("spoke with the other end to pair", None),
        Ok(Went::Wrote { unsaid: None, .. }) => ("wrote the other end a letter", None),
        Ok(Went::Wrote {
            unsaid: Some(_), ..
        }) => ("wrote a letter but more remains", None),
        Ok(Went::Nowhere) => ("waits for this network's next block", None),
        Ok(Went::Told) => ("the other end was told all of it", None),
        Ok(Went::Waits(_)) => ("waits for the other end", None),
        Ok(Went::Ended) => ("the link is over", None),
        Err(Failed::Ours(error)) => ("failed here", Some(&error.code)),
        Err(Failed::Theirs(error)) => ("failed at the other end", Some(&error.code)),
        Err(Failed::Away(error)) => ("the other end is away", Some(&error.code)),
    };
    match code {
        Some(code) => ctx.log(said, &[("link", &link), ("code", &Text(code))]),
        None => ctx.log(said, &[("link", &link)]),
    }
}

async fn is_left_to_the_next_look(ctx: &Ctx, link: LinkId) -> Result<bool, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    if !placed::looked_at_again(ctx, &crosspond, link)? {
        return Ok(false);
    }
    let node = hosted::placement(ctx).await?.node;
    Ok(placed::stuck(ctx, &crosspond, link, Way::Writing, &node)?.is_some())
}

pub(crate) async fn stuck(
    ctx: &Ctx,
    link: LinkId,
    way: Way,
    why: Option<String>,
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let node = hosted::placement(ctx).await?.node;
    let kept = placed::stuck(ctx, &crosspond, link, way, &node)?;
    let is_away = placed::is_away(ctx, &crosspond, link, &node)?;
    let is_of_this_way = way == Way::Reading || is_away == (way == Way::Away);
    let known = is_of_this_way && reason(kept.as_deref()) == reason(why.as_deref());
    let waits = way != Way::Reading && why.is_some();
    if known && (!waits || placed::looked_at_again(ctx, &crosspond, link)?) {
        return Ok(());
    }
    hosted::submit(ctx, &Op::Stuck { link, way, why }).await
}

pub fn reason(why: Option<&str>) -> Option<&str> {
    why.map(|why| why.split_once(": ").map_or(why, |(reason, _)| reason))
}

pub(crate) async fn meet(ctx: &Ctx) -> Result<(), Error> {
    match hosted::named(ctx).await? {
        true => hosted::alone(ctx, "meeting", met(ctx, &hosted::crosspond(ctx)?)).await,
        false => Ok(()),
    }
}

async fn met(ctx: &Ctx, crosspond: &str) -> Result<(), Error> {
    let coordinators = hosted::coordinators(ctx).await?;
    let mut speaking = Vec::new();
    for relay in placed::named(ctx, crosspond)? {
        if hosted::runs(ctx, &relay.key).await? {
            speaking.push(relay);
        }
    }
    let told = coordinators == placed::meeting(ctx, crosspond)?.unwrap_or_default()
        && speaking == placed::halos(ctx, crosspond)?;
    match told {
        true => Ok(()),
        false => hosted::submit(ctx, &Op::Meet).await,
    }
}

async fn keep(ctx: &Ctx, crosspond: &str, live: &[LinkId]) -> Result<(), Error> {
    let mut peers = Vec::new();
    let mut coordinators = Vec::new();
    for link in live {
        peers.extend(relays_of(ctx, *link)?.iter().map(kept));
        if let Some(meeting) = placed::meets(ctx, crosspond, *link)? {
            coordinators.extend(meeting.list);
        }
    }
    let connecting = placed::connecting(ctx, crosspond)?.into_iter();
    for (_, held) in connecting.filter(|(_, held)| held.stage == Stage::Finding) {
        peers.extend(held.relays.iter().map(kept));
        coordinators.extend(held.meeting.list);
    }
    hosted::keep(ctx, peers, coordinators).await
}

async fn relay(ctx: &Ctx, link: LinkId, relays: &[Relay]) -> Result<Went, Failed> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return pairing::confirm(ctx, link, &ours, relays).await;
    };
    if ours.closed {
        return letters::closing(ctx, link, peer, relays).await;
    }
    letters::deliver(ctx, link, peer, &ours, relays).await
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trusting {
    pub epoch: u64,
    pub validators: Vec<Vec<u8>>,
}

impl Trusting {
    pub fn reported(taken: &Taken) -> Trusting {
        Trusting {
            epoch: taken.epoch,
            validators: seated(&taken.validators),
        }
    }
}

pub(crate) fn seated(validators: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut seated = validators.to_vec();
    seated.sort();
    seated
}

pub fn rotated(rows: &Rows, trusting: &Trusting) -> bool {
    (rows.header.as_ref()).is_some_and(|header| seated(&header.validators) != trusting.validators)
}

pub async fn catch_up<T>(
    through: &mut T,
    trusting: &mut Trusting,
    mut page: impl AsyncFnMut(&mut T, Option<u64>) -> Result<Changes, Error>,
    mut land: impl AsyncFnMut(&mut T, Header) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut after = Some(trusting.epoch);
    loop {
        let Changes { changes, next } = page(through, after).await?;
        for Change { epoch, header } in changes {
            let validators = seated(&header.validators);
            let trusted_already = validators == trusting.validators;
            if trusted_already {
                continue;
            }
            land(through, header).await?;
            *trusting = Trusting { epoch, validators };
        }
        let Some(next) = next else {
            return Ok(());
        };
        after = Some(next);
    }
}

fn older(peer: LinkId, rows: Option<Rows>) -> Result<Option<Op>, Error> {
    let Some(rows) = rows else {
        return Ok(None);
    };
    Ok(crosspond_contract::older::ops(peer, &rows)?
        .into_iter()
        .next())
}

pub(crate) async fn due_deliveries(
    ctx: &Ctx,
    link: LinkId,
    theirs: &Link,
) -> Result<Option<Op>, Error> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return Ok(None);
    };
    let owing = Owing {
        link,
        network: &ours.name,
        held: theirs.header,
    };
    let unsent = unsent(ctx, link, theirs.next_in)?;
    older(peer, delivery(ctx, &owing, &unsent).await?.rows)
}

pub(crate) async fn due_pictures(
    ctx: &Ctx,
    link: LinkId,
    wanted: Vec<(AccountNumber, BlobId)>,
) -> Result<Option<Op>, Error> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return Ok(None);
    };
    Ok(pictures(ctx, &ours.name, peer, wanted)
        .await?
        .into_iter()
        .next())
}

pub(crate) async fn due_acks(
    ctx: &Ctx,
    link: LinkId,
    theirs: &Link,
    still: Vec<u64>,
) -> Result<Option<Op>, Error> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return Ok(None);
    };
    let mut asked = answered(ctx, link)?;
    asked.retain(|answered| still.contains(&answered.seq));
    let owing = Owing {
        link,
        network: &ours.name,
        held: theirs.header,
    };
    let acks = acks(ctx, &owing, &asked).await?;
    older(peer, acks.rows.into_iter().next())
}

/// One link as this end writes over it: its handle here, the other network's name and the newest
/// height it holds a header of.
pub(crate) struct Owing<'a> {
    pub(crate) link: LinkId,
    pub(crate) network: &'a str,
    pub(crate) held: Option<u64>,
}

pub(crate) async fn proven(ctx: &Ctx, held: Option<u64>, rows: Vec<Sought>) -> Result<Rows, Error> {
    let keys: Vec<Vec<u8>> = rows.iter().map(|row| row.key.clone()).collect();
    let Proof {
        height,
        header,
        found,
    } = prove(ctx, rows).await?;
    let row = |(key, found): (Vec<u8>, Found)| match found {
        Found::Written { value, proof } => Some(Row { key, value, proof }),
        Found::Absent | Found::Before(_) | Found::Unheld => None,
    };
    Ok(Rows {
        height,
        header: carried(held, height, header),
        rows: keys.into_iter().zip(found).filter_map(row).collect(),
    })
}

#[derive(Default)]
pub(crate) struct Delivery {
    pub(crate) rows: Option<Rows>,
    pub(crate) unheld: Option<u64>,
}

pub(crate) async fn delivery(
    ctx: &Ctx,
    owing: &Owing<'_>,
    unsent: &[Packet],
) -> Result<Delivery, Error> {
    let link = owing.link;
    let Some(first) = unsent.first().map(|packet| packet.seq) else {
        return Ok(Delivery::default());
    };
    let crosspond = hosted::crosspond(ctx)?;
    let reads_cards =
        placed::peer_reads(ctx, &crosspond, link)?.is_some_and(|level| level >= READS_CARDS);
    let mut rows = Vec::new();
    for Packet { seq, .. } in unsent {
        let committed = commitment_key(link, *seq);
        let sent = placed::written_at(ctx, &crosspond, &committed)?;
        rows.push(Sought::newest(committed));
        if !reads_cards {
            continue;
        }
        for key in [cards_key(link, *seq), people_key(link, *seq)] {
            let stands = placed::row(ctx, &crosspond, key.clone())?.is_some();
            rows.extend(stands.then(|| Sought::newest(key).since(sent)));
        }
    }
    if let Some(n) = placed::low(ctx, &crosspond, link)? {
        rows.push(Sought::newest(low_key(link, n)).beside());
    }
    let Rows {
        height,
        header,
        rows,
    } = proven(ctx, owing.held, rows).await?;
    let (packets, low) = delivered(first, rows);
    let unheld = unsent.get(packets.len()).map(|packet| packet.seq);
    if packets.is_empty() {
        return Ok(Delivery { rows: None, unheld });
    }
    let bare = Rows {
        height,
        header,
        rows: Vec::new(),
    };
    let rows = fitted(owing.network, &bare, packets, low)?;
    Ok(Delivery {
        rows: Some(rows),
        unheld,
    })
}

pub fn delivered(first: u64, rows: Vec<Row>) -> (Vec<Vec<Row>>, Option<Row>) {
    let mut packets: Vec<Vec<Row>> = Vec::new();
    let mut low = None;
    let mut next = first;
    for row in rows {
        match Place::of(&row.key) {
            Some(Place::Packet { seq, .. }) if seq == next => {
                next = next.saturating_add(1);
                packets.push(vec![row]);
            }
            Some(Place::Cards { seq, .. } | Place::People { seq, .. })
                if seq.saturating_add(1) == next =>
            {
                if let Some(packet) = packets.last_mut() {
                    packet.push(row);
                }
            }
            Some(Place::Low { .. }) => low = Some(row),
            _ => {}
        }
    }
    (packets, low)
}

pub(crate) async fn pictures(
    ctx: &Ctx,
    network: &str,
    link: LinkId,
    wanted: Vec<(AccountNumber, BlobId)>,
) -> Result<Vec<Op>, Error> {
    let most = max_packet(network);
    let empty = abi::encode(&Op::DeliverPictures {
        link,
        pictures: Vec::new(),
    })
    .len();
    let mut ops = Vec::new();
    let mut batch = Vec::new();
    let mut used = empty;
    for (account, avatar) in wanted {
        let Some(picture) = our_picture(ctx, account, avatar).await? else {
            continue;
        };
        let size = abi::encode(&picture).len();
        let fits_alone = empty.saturating_add(size) <= most;
        if !fits_alone {
            continue;
        }
        let fits = used.saturating_add(size) <= most;
        if !fits {
            let full = std::mem::take(&mut batch);
            ops.push(Op::DeliverPictures {
                link,
                pictures: full,
            });
            used = empty;
        }
        used = used.saturating_add(size);
        batch.push(picture);
    }
    if !batch.is_empty() {
        ops.push(Op::DeliverPictures {
            link,
            pictures: batch,
        });
    }
    Ok(ops)
}

async fn our_picture(
    ctx: &Ctx,
    account: AccountNumber,
    avatar: BlobId,
) -> Result<Option<Picture>, Error> {
    use identity_role::{Query, Reply};
    let identity = ctx
        .env()
        .roles
        .bound(abi::role::IDENTITY)
        .map_err(program::kernel::error_from)?
        .clone();
    let asked = Query::Crossing { number: account };
    let named = match hosted::asked::<Query, Reply>(ctx, &identity, &asked).await? {
        Reply::Crossing(card) => card
            .and_then(|card| card.read())
            .is_some_and(|card| card.avatar == Some(avatar)),
        _ => false,
    };
    if !named {
        return Ok(None);
    }
    Ok(ctx.blob_get(avatar).map(|blob| Picture {
        account,
        kind: blob.kind,
        body: blob.body,
    }))
}

#[derive(Default)]
pub(crate) struct Acks {
    pub(crate) rows: Vec<Rows>,
    pub(crate) seqs: Vec<u64>,
}

pub(crate) async fn acks(
    ctx: &Ctx,
    owing: &Owing<'_>,
    answered: &[Answered],
) -> Result<Acks, Error> {
    if answered.is_empty() {
        return Ok(Acks::default());
    }
    let rows = (answered.iter())
        .map(|ack| Sought::newest(settled_key(owing.link, ack.seq)).since(ack.at))
        .collect();
    let mut settled = proven(ctx, owing.held, rows).await?;
    let seq = |row: &Row| match Place::of(&row.key) {
        Some(Place::Settled { seq, .. }) => Some(seq),
        _ => None,
    };
    let seqs = settled.rows.iter().filter_map(seq).collect();
    let acks = (settled.rows.drain(..)).map(|ack| vec![ack]).collect();
    Ok(Acks {
        rows: batched(owing.network, &settled, acks)?,
        seqs,
    })
}

/// A stream to the first relay that takes one. Where none does, the other network is away if the halo
/// says so of each. The halo has it from coordinators, which know only who meets others at one, so its
/// word counts for a network that named where it does.
pub(crate) async fn reach(
    ctx: &Ctx,
    link: LinkId,
    meta: &Meta,
    relays: &[Relay],
) -> Result<Option<Stream>, Failed> {
    if relays.is_empty() {
        return Ok(None);
    }
    let meeting = placed::meets(ctx, &hosted::crosspond(ctx)?, link)?;
    let meets_others = meeting.is_some_and(|meeting| !meeting.list.is_empty());
    reach_one(ctx, meta, relays, meets_others).await.map(Some)
}

pub(crate) async fn reach_one(
    ctx: &Ctx,
    meta: &Meta,
    relays: &[Relay],
    meets_others: bool,
) -> Result<Stream, Failed> {
    let meta = abi::encode(meta);
    let mut said = Vec::new();
    let mut every_one_is_away = true;
    for relay in relays {
        let abi::role::halo::KeptPeer { key, at } = kept(relay);
        match hosted::open(ctx, &key, at.as_deref(), &meta).await {
            Ok(stream) => return Ok(Stream::new(stream)),
            Err(error) => {
                every_one_is_away &= error.code == code::AWAY;
                said.extend(at.map(|at| format!("{at}: {}", error.message)));
            }
        }
    }
    let none_answered = "none of its computers answered".to_owned();
    Err(match (every_one_is_away && meets_others, said.is_empty()) {
        (true, _) => Failed::Away(program::wrong_state(
            "none of its computers is on right now",
        )),
        (false, true) => Failed::Theirs(program::wrong_state(none_answered)),
        (false, false) => {
            let why = format!("{none_answered}: {}", said.join("; "));
            Failed::Theirs(program::wrong_state(why))
        }
    })
}

pub(crate) async fn prove(ctx: &Ctx, mut rows: Vec<Sought>) -> Result<Proof, Error> {
    let program = hosted::crosspond(ctx)?;
    for row in &mut rows {
        if row.since.is_none() {
            row.since = placed::written_at(ctx, &program, &row.key)?;
        }
    }
    let page = async |rows| {
        let program = program.clone();
        hosted::prove(ctx, &Prove { program, rows }).await
    };
    let Walked {
        close,
        header,
        found,
    } = walk(rows, page).await?;
    Ok(Proof {
        height: close,
        header,
        found,
    })
}

pub fn kept(relay: &Relay) -> abi::role::halo::KeptPeer {
    let addressed = !relay.at.is_empty();
    abi::role::halo::KeptPeer {
        key: relay.key.clone(),
        at: addressed.then(|| relay.at.clone()),
    }
}

pub(crate) fn unsent(ctx: &Ctx, link: LinkId, next_in: u64) -> Result<Vec<Packet>, Error> {
    outbound(ctx, link, next_in.saturating_sub(1))
}

pub fn carried(held: Option<u64>, height: u64, header: Header) -> Option<Header> {
    let behind = held.is_none_or(|held| held < height);
    behind.then_some(header)
}

fn fitting(
    network: &str,
    bare: &Rows,
    groups: impl IntoIterator<Item = Vec<Row>>,
) -> Result<(Rows, usize), Error> {
    let size = |rows: &[Row]| rows.iter().map(|row| abi::encode(row).len()).sum::<usize>();
    let most = max_landing(network);
    let mut rows = bare.clone();
    let mut count = 0;
    let mut used = abi::encode(&Op::Rows {
        link: 0,
        rows: rows.clone(),
    })
    .len();
    for group in groups {
        used = used.saturating_add(size(&group));
        if used > most {
            break;
        }
        rows.rows.extend(group);
        count += 1;
    }
    match count {
        0 => Err(program::wrong_state(
            "one proof is past what a frame to the linked network carries",
        )),
        _ => Ok((rows, count)),
    }
}

pub fn fitted(
    network: &str,
    bare: &Rows,
    groups: Vec<Vec<Row>>,
    low: Option<Row>,
) -> Result<Rows, Error> {
    let groups = groups.into_iter().chain(low.map(|low| vec![low]));
    Ok(fitting(network, bare, groups)?.0)
}

pub fn batched(network: &str, bare: &Rows, groups: Vec<Vec<Row>>) -> Result<Vec<Rows>, Error> {
    let mut batches = Vec::new();
    let mut rest = groups.as_slice();
    while !rest.is_empty() {
        let (rows, count) = fitting(network, bare, rest.iter().cloned())?;
        batches.push(rows);
        rest = rest.split_at(count).1;
    }
    Ok(batches)
}

pub(crate) fn relays_of(ctx: &Ctx, link: LinkId) -> Result<Vec<Relay>, Error> {
    placed::relays_of(ctx, &hosted::crosspond(ctx)?, link)
}

pub(crate) fn our_link(ctx: &Ctx, link: LinkId) -> Result<Link, Error> {
    placed::link(ctx, &hosted::crosspond(ctx)?, link)?
        .ok_or_else(|| program::wrong_state(format!("relays name link {link}, which is no link")))
}

fn outbound(ctx: &Ctx, link: LinkId, after: u64) -> Result<Vec<Packet>, Error> {
    let (owed, _) = placed::outbound(ctx, &hosted::crosspond(ctx)?, link, after, None)?;
    Ok(owed)
}

pub(crate) fn answered(ctx: &Ctx, link: LinkId) -> Result<Vec<Answered>, Error> {
    placed::answered(ctx, &hosted::crosspond(ctx)?, link)
}
