//! The near end: on each head, every link's relays and the coordinators they meet at kept on the
//! lane, and for each link, one run at a time, a letter of what the other end lacks (`letters`); a
//! link without a peer confirms or joins. The proofs and ops letters and older relays' asks carry.
use std::pin::Pin;

use abi::prove::{Asked, Change, Changes, Found, Prove, Proved};
use abi::role::halo::Lock;
use abi::{AccountNumber, BlobId, NetworkId};
use crosspond::Genesis;
use crosspond::placed::{self, Answered};
use crosspond_contract::{
    Acked, Carded, Cards, Header, Link, LinkId, Op, Packet, Picture, Proven, ProvenAck, ProvenLow,
    READS_CARDS, Relay, Settled, Taken, Way, cards_key, commitment_key, halos_key, low_key,
    max_packet, opened_key, settled_key,
};
use program::awaiting::all;
use program::{Ctx, Error};

use crate::wire::{Ask, Meta, Paired, Stream, Told};
use crate::{carried, hosted, letters};

pub(crate) struct Proof {
    pub(crate) height: u64,
    pub(crate) header: Header,
    pub(crate) found: Vec<Found>,
}

pub(crate) async fn every_link(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let node = hosted::placement(ctx).await?.node;
    let named = placed::named(ctx, &crosspond)?;
    if named.iter().all(|relay| relay.key != node) {
        return Ok(());
    }
    let mut links = Vec::new();
    let mut after = None;
    loop {
        let (page, next) = placed::relays(ctx, &crosspond, after)?;
        links.extend(page);
        let Some(next) = next else {
            break;
        };
        after = Some(next);
    }
    let mut runs: Vec<Run> = vec![Box::pin(network(ctx, &crosspond, &links))];
    for (link, relays) in &links {
        runs.push(Box::pin(alone(ctx, *link, relays)));
    }
    all(runs).await.into_iter().collect()
}

pub(crate) type Run<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>;

async fn network(ctx: &Ctx, crosspond: &str, links: &[(LinkId, Vec<Relay>)]) -> Result<(), Error> {
    let name = b"network".to_vec();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return Ok(());
    }
    let ran = [
        carried::speak(ctx).await,
        carried::carry(ctx).await,
        meet(ctx, crosspond).await,
        keep(ctx, crosspond, links).await,
    ];
    hosted::unlock(ctx, name).await?;
    ran.into_iter().collect()
}

pub(crate) async fn alone(ctx: &Ctx, link: LinkId, relays: &[Relay]) -> Result<(), Error> {
    let name = format!("relay/{link}").into_bytes();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return Ok(());
    }
    let relayed = relay(ctx, link, relays).await;
    let why = relayed.as_ref().err().map(|error| error.message.clone());
    let kept = stuck(ctx, link, Way::Writing, why).await;
    hosted::unlock(ctx, name).await?;
    relayed.and(kept)
}

pub(crate) async fn stuck(
    ctx: &Ctx,
    link: LinkId,
    way: Way,
    why: Option<String>,
) -> Result<(), Error> {
    let kept = placed::stuck(ctx, &hosted::crosspond(ctx)?, link, way)?;
    if reason(kept.as_deref()) == reason(why.as_deref()) {
        return Ok(());
    }
    hosted::submit(ctx, &Op::Stuck { link, way, why }).await
}

pub fn reason(why: Option<&str>) -> Option<&str> {
    why.map(|why| why.split_once(": ").map_or(why, |(reason, _)| reason))
}

async fn meet(ctx: &Ctx, crosspond: &str) -> Result<(), Error> {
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

async fn keep(ctx: &Ctx, crosspond: &str, links: &[(LinkId, Vec<Relay>)]) -> Result<(), Error> {
    let mut peers = Vec::new();
    let mut coordinators = Vec::new();
    for (link, relays) in links {
        if our_link(ctx, *link)?.closed {
            continue;
        }
        peers.extend(relays.iter().map(kept));
        if let Some(meeting) = placed::meets(ctx, crosspond, *link)? {
            coordinators.extend(meeting.list);
        }
    }
    hosted::keep(ctx, peers, coordinators).await
}

async fn relay(ctx: &Ctx, link: LinkId, relays: &[Relay]) -> Result<(), Error> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return confirm(ctx, link, &ours, relays).await;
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

fn seated(validators: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut seated = validators.to_vec();
    seated.sort();
    seated
}

fn carried_header(op: &Op) -> Option<&Header> {
    match op {
        Op::DeliverProven { header, .. } => header.as_ref(),
        Op::Acked { acked, .. } => acked.header.as_ref(),
        Op::DeliverCarded { header, .. }
        | Op::PeerReads { header, .. }
        | Op::Heard { header, .. }
        | Op::Meets { header, .. }
        | Op::Reported { header, .. }
        | Op::Stands { header, .. }
        | Op::Closed { header, .. } => header.as_ref(),
        Op::Open { .. }
        | Op::Repin { .. }
        | Op::Close { .. }
        | Op::Port { .. }
        | Op::Send { .. }
        | Op::SendFor { .. }
        | Op::Header { .. }
        | Op::Hold { .. }
        | Op::Relays { .. }
        | Op::Join { .. }
        | Op::Door { .. }
        | Op::Confirm { .. }
        | Op::Halos { .. }
        | Op::Genesis { .. }
        | Op::Link { .. }
        | Op::Introduce { .. }
        | Op::Connect { .. }
        | Op::Discovered { .. }
        | Op::DiscoveryFailed { .. }
        | Op::Period { .. }
        | Op::SendAbout { .. }
        | Op::DeliverPictures { .. }
        | Op::Spoken { .. }
        | Op::Offer { .. }
        | Op::Withdraw { .. }
        | Op::Request { .. }
        | Op::Claim { .. }
        | Op::Serve { .. }
        | Op::Received { .. }
        | Op::Failed { .. }
        | Op::Cancel { .. }
        | Op::Said { .. }
        | Op::Unspoken { .. }
        | Op::Meet
        | Op::Letters { .. }
        | Op::Written { .. }
        | Op::Learn { .. }
        | Op::Recorded { .. }
        | Op::Unrecorded { .. }
        | Op::Stand { .. }
        | Op::Stuck { .. }
        | Op::End { .. }
        | Op::Later { .. }
        | Op::Settle { .. }
        | Op::Watch { .. }
        | Op::Told { .. } => None,
    }
}

pub fn rotated(op: &Op, trusting: &Trusting) -> bool {
    carried_header(op).is_some_and(|header| seated(&header.validators) != trusting.validators)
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

pub(crate) async fn due_deliveries(
    ctx: &Ctx,
    link: LinkId,
    theirs: &Link,
) -> Result<Option<Op>, Error> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return Ok(None);
    };
    let unsent = unsent(ctx, link, theirs.next_in)?;
    let reads_cards = placed::peer_reads(ctx, &hosted::crosspond(ctx)?, link)?
        .is_some_and(|level| level >= READS_CARDS);
    delivery(ctx, link, peer, &ours, theirs.header, unsent, reads_cards).await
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
    let seqs = answered(ctx, link)?
        .into_iter()
        .map(|answered| answered.seq)
        .filter(|seq| still.contains(seq))
        .collect();
    let acks = acks(ctx, link, peer, &ours, theirs.header, seqs).await?;
    Ok(acks.into_iter().next())
}

async fn confirm(ctx: &Ctx, link: LinkId, ours: &Link, relays: &[Relay]) -> Result<(), Error> {
    if ours.closed {
        return Ok(());
    }
    let network = placed::home(ctx, &hosted::crosspond(ctx)?)?;
    let pairing = Meta::Pairing {
        network,
        peer: link,
    };
    let Some(mut there) = reach(ctx, &pairing, relays).await? else {
        return Err(program::wrong_state(
            "the linked network names no relay, and pairing opens a stream to one",
        ));
    };
    let settled = match pairings(ctx, &mut there).await {
        Ok(paired) if paired.is_empty() => join(ctx, &mut there, network, link).await,
        Ok(paired) => match confirmed(ctx, link, paired).await {
            Ok(()) => return hosted::finish(ctx, there.id).await,
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    };
    hosted::finish(ctx, there.id).await?;
    settled
}

async fn pairings(ctx: &Ctx, there: &mut Stream) -> Result<Vec<Paired>, Error> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let Told::Opened { paired, next } = there.ask(ctx, &Ask::Opened { after }).await? else {
            return Err(program::wrong_state(
                "the relay answered Opened with another",
            ));
        };
        found.extend(paired);
        match next {
            Some(next) => after = Some(next),
            None => return Ok(found),
        }
    }
}

async fn confirmed(ctx: &Ctx, link: LinkId, paired: Vec<Paired>) -> Result<(), Error> {
    for Paired {
        link: peer,
        header,
        proof,
    } in paired
    {
        let confirm = Op::Confirm {
            link,
            peer,
            header,
            opened: proof,
        };
        hosted::land(ctx, &confirm).await?;
    }
    Ok(())
}

async fn join(
    ctx: &Ctx,
    there: &mut Stream,
    network: NetworkId,
    link: LinkId,
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let Some(Genesis {
        name,
        time,
        epoch_length,
    }) = placed::genesis(ctx, &crosspond)?
    else {
        return Err(program::wrong_state(
            "crosspond holds no Genesis: its steward sends Genesis { time, epoch_length } once",
        ));
    };
    let Some(epoch_length) = epoch_length else {
        return Err(program::wrong_state(
            "Genesis holds no epoch length: its steward sends Genesis { time, epoch_length }",
        ));
    };
    let Some(opened) = placed::opened(ctx, &crosspond, link)? else {
        return Err(program::wrong_state(format!(
            "link {link} holds no Opened row"
        )));
    };
    let halos = placed::halos(ctx, &crosspond)?;
    if halos.is_empty() {
        return Err(program::wrong_state(
            "this network names no Halos, and a Join names the halos that relay it",
        ));
    }
    let rows = vec![
        asked(opened_key(link), Some(abi::encode(&opened))),
        asked(halos_key(), Some(abi::encode(&halos))),
    ];
    let Proof { header, found, .. } = prove(ctx, rows).await?;
    let Ok(
        [
            Found::Written { proof: opened, .. },
            Found::Written {
                proof: halos_proof, ..
            },
        ],
    ) = <[Found; 2]>::try_from(found)
    else {
        return Err(program::wrong_state(
            "the newest close holds this link's Opened row or the Halos row not yet; the next \
             head tries again",
        ));
    };
    let join = Op::Join {
        network,
        name,
        genesis: time,
        epoch_length,
        header,
        peer: link,
        opened,
        halos,
        halos_proof,
    };
    match there.ask(ctx, &Ask::Join(Box::new(join))).await? {
        Told::Landed(landed) => landed.map_err(program::kernel::error_from),
        _ => Err(program::wrong_state("the relay answered Join with another")),
    }
}

pub(crate) async fn delivery(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    held: Option<u64>,
    mut unsent: Vec<Packet>,
    reads_cards: bool,
) -> Result<Option<Op>, Error> {
    if unsent.is_empty() {
        return Ok(None);
    }
    let crosspond = hosted::crosspond(ctx)?;
    let mut carded = Vec::new();
    if reads_cards {
        for packet in &unsent {
            carded.push(placed::cards(ctx, &crosspond, link, packet.seq)?);
        }
    }
    let first_carries_cards = carded.first().is_some_and(Option::is_some);
    if first_carries_cards {
        let cards: Vec<Cards> = carded.into_iter().map_while(|cards| cards).collect();
        unsent.truncate(cards.len());
        return carded_delivery(ctx, link, peer, ours, held, unsent, cards).await;
    }
    let without_cards = carded.iter().take_while(|cards| cards.is_none()).count();
    if reads_cards {
        unsent.truncate(without_cards);
    }
    let low = low(ctx, link)?;
    let mut rows: Vec<Asked> = unsent
        .iter()
        .map(|packet| asked(commitment_key(link, packet.seq), Some(abi::encode(packet))))
        .collect();
    if let Some(n) = low {
        rows.push(asked(low_key(link, n), None));
    }
    let mut proof = prove(ctx, rows).await?;
    let proven_low = match low {
        Some(n) => match proof.found.pop() {
            Some(Found::Written { proof, .. }) => Some(ProvenLow { n, proof }),
            _ => None,
        },
        None => None,
    };
    let packets = delivered(unsent, proof.found);
    if packets.is_empty() {
        return Ok(None);
    }
    let header = carried(held, proof.height, proof.header);
    let deliver = |packets: Vec<Proven>| Op::DeliverProven {
        link: peer,
        height: proof.height,
        header: header.clone(),
        low: proven_low.clone(),
        packets,
    };
    fitted(&ours.name, packets, deliver).map(Some)
}

async fn carded_delivery(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    held: Option<u64>,
    unsent: Vec<Packet>,
    cards: Vec<Cards>,
) -> Result<Option<Op>, Error> {
    let low = low(ctx, link)?;
    let mut rows = Vec::new();
    for (packet, carried) in unsent.iter().zip(&cards) {
        rows.push(asked(
            commitment_key(link, packet.seq),
            Some(abi::encode(packet)),
        ));
        rows.push(asked(
            cards_key(link, packet.seq),
            Some(abi::encode(carried)),
        ));
    }
    if let Some(n) = low {
        rows.push(asked(low_key(link, n), None));
    }
    let mut proof = prove(ctx, rows).await?;
    let proven_low = match low {
        Some(n) => match proof.found.pop() {
            Some(Found::Written { proof, .. }) => Some(ProvenLow { n, proof }),
            _ => None,
        },
        None => None,
    };
    let mut found = proof.found.into_iter();
    let mut packets = Vec::new();
    for (packet, carried) in unsent.into_iter().zip(cards) {
        let (Some(Found::Written { proof: held, .. }), Some(Found::Written { proof: cards, .. })) =
            (found.next(), found.next())
        else {
            break;
        };
        packets.push(Carded {
            proven: Proven {
                packet,
                proof: held,
            },
            cards: carried,
            proof: cards,
        });
    }
    if packets.is_empty() {
        return Ok(None);
    }
    let header = carried(held, proof.height, proof.header);
    let deliver = |packets: Vec<Carded>| Op::DeliverCarded {
        link: peer,
        height: proof.height,
        header: header.clone(),
        low: proven_low.clone(),
        packets,
    };
    fitted(&ours.name, packets, deliver).map(Some)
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
    use identity_contract::{Query, Reply};
    let identity = ctx
        .env()
        .roles
        .bound(abi::role::IDENTITY)
        .map_err(program::kernel::error_from)?
        .clone();
    let asked = Query::HomeCard { number: account };
    let named = match hosted::asked::<Query, Reply>(ctx, &identity, &asked).await? {
        Reply::HomeCard(card) => card.is_some_and(|card| card.avatar == Some(avatar)),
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

pub(crate) async fn acks(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    held: Option<u64>,
    seqs: Vec<u64>,
) -> Result<Vec<Op>, Error> {
    if seqs.is_empty() {
        return Ok(Vec::new());
    }
    let rows = seqs
        .iter()
        .map(|seq| asked(settled_key(link, *seq), None))
        .collect();
    let proof = prove(ctx, rows).await?;
    let acks = settled(proof.found)?;
    let header = carried(held, proof.height, proof.header);
    let acked = |acks: Vec<ProvenAck>| Op::Acked {
        link: peer,
        acked: Acked {
            height: proof.height,
            header: header.clone(),
            acks,
        },
    };
    batched(&ours.name, acks, acked)
}

pub(crate) async fn reach(
    ctx: &Ctx,
    meta: &Meta,
    relays: &[Relay],
) -> Result<Option<Stream>, Error> {
    if relays.is_empty() {
        return Ok(None);
    }
    let meta = abi::encode(meta);
    let mut unreached = Vec::new();
    for relay in relays {
        let abi::role::halo::KeptPeer { key, at } = kept(relay);
        match hosted::open(ctx, &key, at.as_deref(), &meta).await {
            Ok(stream) => return Ok(Some(Stream::new(stream))),
            Err(error) => {
                let reached_by = at.unwrap_or_else(|| "a punch".to_owned());
                unreached.push(format!("{reached_by}: {}", error.message));
            }
        }
    }
    Err(program::wrong_state(format!(
        "no relay of the linked network was reached: {}",
        unreached.join("; ")
    )))
}

pub(crate) async fn prove(ctx: &Ctx, rows: Vec<Asked>) -> Result<Proof, Error> {
    let program = hosted::crosspond(ctx)?;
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

pub struct Walked<C> {
    pub close: C,
    pub header: Header,
    pub found: Vec<Found>,
}

pub async fn walk<C: PartialEq>(
    rows: Vec<Asked>,
    mut page: impl AsyncFnMut(Vec<Asked>) -> Result<(C, Proved), Error>,
) -> Result<Walked<C>, Error> {
    let mut found: Vec<Option<Found>> = vec![None; rows.len()];
    let mut asks = rows.clone();
    let mut under: Option<C> = None;
    loop {
        let open: Vec<usize> = (0..rows.len()).filter(|at| found[*at].is_none()).collect();
        let asked: Vec<Asked> = open.iter().map(|at| asks[*at].clone()).collect();
        let (close, Proved { header, rows: told }) = page(asked).await?;
        let another_close = under.as_ref().is_some_and(|under| *under != close);
        if another_close {
            found = vec![None; rows.len()];
            asks = rows.clone();
            under = None;
            continue;
        }
        if told.len() != open.len() {
            return Err(program::invalid(
                "the proof must answer just the rows asked",
            ));
        }
        for (at, row) in open.into_iter().zip(told) {
            let ask = &mut asks[at];
            if row.key != ask.key {
                return Err(program::invalid(
                    "the proof names another row than the one asked",
                ));
            }
            match row.found {
                Found::Before(end) => {
                    if ask.before.is_some_and(|before| end >= before) {
                        return Err(program::invalid("the proof did not advance its cursor"));
                    }
                    ask.before = Some(end);
                }
                Found::Unheld => {
                    return Err(program::wrong_state(format!(
                        "the node holds too little of its log to prove a row of crosspond: {}",
                        String::from_utf8_lossy(&row.key)
                    )));
                }
                settled => found[at] = Some(settled),
            }
        }
        if found.iter().all(Option::is_some) {
            return Ok(Walked {
                close,
                header,
                found: found.into_iter().flatten().collect(),
            });
        }
        under = Some(close);
    }
}

pub fn kept(relay: &Relay) -> abi::role::halo::KeptPeer {
    let addressed = !relay.at.is_empty();
    abi::role::halo::KeptPeer {
        key: relay.key.clone(),
        at: addressed.then(|| relay.at.clone()),
    }
}

pub fn undialable(halos: &[Relay]) -> bool {
    halos.iter().all(|relay| relay.at.is_empty())
}

fn asked(key: Vec<u8>, value: Option<Vec<u8>>) -> Asked {
    Asked {
        key,
        value,
        before: None,
    }
}

pub(crate) fn unsent(ctx: &Ctx, link: LinkId, next_in: u64) -> Result<Vec<Packet>, Error> {
    outbound(ctx, link, next_in.saturating_sub(1))
}

pub fn delivered(packets: Vec<Packet>, found: Vec<Found>) -> Vec<Proven> {
    packets
        .into_iter()
        .zip(found)
        .map_while(|(packet, found)| match found {
            Found::Written { proof, .. } => Some(Proven { packet, proof }),
            Found::Absent | Found::Before(_) | Found::Unheld => None,
        })
        .collect()
}

pub fn settled(found: Vec<Found>) -> Result<Vec<ProvenAck>, Error> {
    let mut acks = Vec::new();
    for found in found {
        let Found::Written { value, proof } = found else {
            continue;
        };
        let settled: Settled = abi::decode(&value).map_err(program::kernel::error_from)?;
        acks.push(ProvenAck { settled, proof });
    }
    Ok(acks)
}

pub fn carried(held: Option<u64>, height: u64, header: Header) -> Option<Header> {
    let behind = held.is_none_or(|held| held < height);
    behind.then_some(header)
}

fn fitting<T: Clone>(
    network: &str,
    items: &[T],
    op: &impl Fn(Vec<T>) -> Op,
) -> Result<(Op, usize), Error> {
    let most = max_packet(network);
    (1..=items.len())
        .rev()
        .map(|count| (op(items[..count].to_vec()), count))
        .find(|(built, _)| abi::encode(built).len() <= most)
        .ok_or_else(|| {
            program::wrong_state("one proof is past what a frame to the linked network carries")
        })
}

pub fn fitted<T: Clone>(
    network: &str,
    items: Vec<T>,
    op: impl Fn(Vec<T>) -> Op,
) -> Result<Op, Error> {
    Ok(fitting(network, &items, &op)?.0)
}

pub fn batched<T: Clone>(
    network: &str,
    items: Vec<T>,
    op: impl Fn(Vec<T>) -> Op,
) -> Result<Vec<Op>, Error> {
    let mut batches = Vec::new();
    let mut rest = items.as_slice();
    while !rest.is_empty() {
        let (built, count) = fitting(network, rest, &op)?;
        batches.push(built);
        rest = &rest[count..];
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

fn low(ctx: &Ctx, link: LinkId) -> Result<Option<u64>, Error> {
    placed::low(ctx, &hosted::crosspond(ctx)?, link)
}
