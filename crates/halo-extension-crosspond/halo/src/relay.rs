//! The near end: on each head, every link's relays and the coordinators they meet at kept on the
//! lane, and for each link what this network owes, its acks and pictures, landed there, and what it
//! is owed fetched back when no halo of ours has an address; a link without a peer confirms or joins.
use abi::prove::{Asked, Change, Changes, Found, Prove};
use abi::role::halo::Lock;
use abi::{AccountNumber, BlobId, NetworkId};
use crosspond::{Genesis, placed};
use crosspond_contract::{
    Acked, Carded, Cards, Header, Link, LinkId, Op, Packet, Picture, Proven, ProvenAck, ProvenLow,
    READS_CARDS, Relay, Settled, cards_key, commitment_key, halos_key, low_key, max_packet,
    opened_key, settled_key,
};
use program::{Ctx, Error};

use crate::served::landable;
use crate::wire::{Ask, Meeting, Meta, Paired, Stream, Told};
use crate::{carried, hosted};

pub(crate) struct Proof {
    pub(crate) height: u64,
    pub(crate) header: Header,
    pub(crate) found: Vec<Found>,
}

pub(crate) async fn every_link(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let met = meet(ctx, &crosspond).await;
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
    let mut ran = vec![met, keep(ctx, &crosspond, &links).await];
    for (link, relays) in links {
        ran.push(alone(ctx, link, &relays).await);
    }
    ran.into_iter().collect()
}

pub(crate) async fn alone(ctx: &Ctx, link: LinkId, relays: &[Relay]) -> Result<(), Error> {
    let name = format!("relay/{link}").into_bytes();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return Ok(());
    }
    let relayed = relay(ctx, link, relays).await;
    hosted::unlock(ctx, name).await?;
    relayed
}

async fn meet(ctx: &Ctx, crosspond: &str) -> Result<(), Error> {
    let named = hosted::coordinators(ctx).await?;
    let kept = placed::meeting(ctx, crosspond)?.unwrap_or_default();
    if kept == named {
        return Ok(());
    }
    hosted::submit(ctx, &Op::Meet).await
}

async fn keep(ctx: &Ctx, crosspond: &str, links: &[(LinkId, Vec<Relay>)]) -> Result<(), Error> {
    let mut peers = Vec::new();
    let mut coordinators = Vec::new();
    for (link, relays) in links {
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
    let owed = outbound(ctx, link, 0)?;
    let answered = answered(ctx, link)?;
    let fetches = undialable(&placed::halos(ctx, &hosted::crosspond(ctx)?)?);
    let speech = carried::due(ctx, link)?;
    let idle = owed.is_empty() && answered.is_empty() && !fetches && !speech;
    if idle {
        return Ok(());
    }
    let Some(mut there) = reach(ctx, &Meta::Link(peer), relays).await? else {
        if fetches {
            return Err(program::wrong_state(format!(
                "link {link}: the linked network names no relay, so no stream can open"
            )));
        }
        return Ok(());
    };
    let theirs = match there.ask(ctx, &Ask::Link).await? {
        Told::Link(Some(row)) => row,
        Told::Link(None) => {
            return Err(program::wrong_state(format!(
                "the other network keeps no link {peer}"
            )));
        }
        _ => return Err(program::wrong_state("the relay answered Link with another")),
    };
    match theirs.peer {
        None => return hosted::finish(ctx, there.id).await,
        Some(paired) if paired != link => {
            return Err(program::wrong_state(format!(
                "the other network's link {peer} pairs with link {paired}, not {link}"
            )));
        }
        Some(_) => {}
    }
    let level = match placed::peer_reads(ctx, &hosted::crosspond(ctx)?, link)? {
        Some(level) => Some(level),
        None => learn_reads(ctx, link, peer, relays).await?,
    };
    let reads_cards = level.is_some_and(|level| level >= READS_CARDS);
    let still: Vec<u64> = owed.iter().map(|packet| packet.seq).collect();
    let unsent = unsent(ctx, link, theirs.next_in)?;
    let mut due = Vec::new();
    due.extend(delivery(ctx, link, peer, &ours, &theirs, unsent, reads_cards).await?);
    if !answered.is_empty() {
        let outstanding = their_outbound(ctx, &mut there).await?;
        due.extend(acks(ctx, link, peer, &ours, &theirs, answered, outstanding).await?);
    }
    let page = async |_: &mut Stream, after: Option<u64>| hosted::changes(ctx, after).await;
    let header = async |there: &mut Stream, header: Header| {
        land(ctx, there, Op::Header { link: peer, header }).await
    };
    let landing = async |there: &mut Stream, op: Op| land(ctx, there, op).await;
    let mut trusting = Trusting::of(&theirs);
    let pushed = carry(&mut there, &mut trusting, due, page, header, landing).await?;
    if reads_cards {
        bring_pictures(ctx, &mut there, peer, &ours).await?;
    }
    let fetched = match fetches {
        true => fetch(ctx, &mut there, link, &ours, still, reads_cards).await?,
        false => Ok(()),
    };
    carried::tell(ctx, &mut there, link, peer, &theirs).await?;
    carried::hear(ctx, &mut there, link, &ours).await?;
    meet_and_finish(ctx, &mut there, link).await?;
    pushed.and(fetched)
}

async fn fetch(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    ours: &Link,
    still: Vec<u64>,
    reads_cards: bool,
) -> Result<Result<(), Error>, Error> {
    let mut asks = vec![
        Ask::Deliveries {
            theirs: Box::new(ours.clone()),
        },
        Ask::Acks {
            theirs: Box::new(ours.clone()),
            still,
        },
    ];
    if reads_cards {
        let (wanted, _) = placed::waiting(ctx, &hosted::crosspond(ctx)?, link, None)?;
        if !wanted.is_empty() {
            asks.push(Ask::Pictures { wanted });
        }
    }
    let mut due = Vec::new();
    for ask in asks {
        let Told::Due(owed) = there.ask(ctx, &ask).await? else {
            return Err(program::wrong_state(
                "the relay answered a fetch with another",
            ));
        };
        let Some(op) = owed else {
            continue;
        };
        if !landable(&op, link) {
            return Err(program::wrong_state(
                "the relay answered a fetch with an op for another link",
            ));
        }
        due.push(*op);
    }
    let page =
        async |there: &mut Stream, after: Option<u64>| changes_there(ctx, there, after).await;
    let header = async |_: &mut Stream, header: Header| {
        hosted::land(ctx, &Op::Header { link, header }).await
    };
    let submit = async |_: &mut Stream, op: Op| hosted::submit(ctx, &op).await;
    let mut trusting = Trusting::of(ours);
    carry(there, &mut trusting, due, page, header, submit).await
}

async fn changes_there(
    ctx: &Ctx,
    there: &mut Stream,
    after: Option<u64>,
) -> Result<Changes, Error> {
    match there.ask(ctx, &Ask::Changes { after }).await? {
        Told::Changes(changes) => Ok(changes),
        _ => Err(program::wrong_state(
            "the relay answered Changes with another",
        )),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trusting {
    pub epoch: u64,
    pub validators: Vec<Vec<u8>>,
}

impl Trusting {
    pub fn of(link: &Link) -> Trusting {
        Trusting {
            epoch: link.trusted,
            validators: seated(&link.validators),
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
        | Op::Meets { header, .. } => header.as_ref(),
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
        | Op::Meet => None,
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

pub async fn carry<T>(
    through: &mut T,
    trusting: &mut Trusting,
    due: Vec<Op>,
    page: impl AsyncFnMut(&mut T, Option<u64>) -> Result<Changes, Error>,
    header: impl AsyncFnMut(&mut T, Header) -> Result<(), Error>,
    mut land: impl AsyncFnMut(&mut T, Op) -> Result<(), Error>,
) -> Result<Result<(), Error>, Error> {
    let caught = match due.iter().any(|op| rotated(op, trusting)) {
        true => catch_up(through, trusting, page, header).await,
        false => Ok(()),
    };
    for op in due {
        land(through, op).await?;
    }
    Ok(caught)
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
    delivery(ctx, link, peer, &ours, theirs, unsent, reads_cards).await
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

async fn learn_reads(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    relays: &[Relay],
) -> Result<Option<u8>, Error> {
    let Some(mut there) = reach(ctx, &Meta::Reads(peer), relays).await? else {
        return Ok(None);
    };
    let told = there.next::<Told>(ctx).await?;
    hosted::finish(ctx, there.id).await?;
    let Some(Told::Reads(Some(read))) = told else {
        return Ok(None);
    };
    let level = read.level;
    let op = Op::PeerReads {
        link,
        height: read.height,
        header: Some(read.header),
        level,
        proof: read.proof,
    };
    hosted::submit(ctx, &op).await?;
    Ok(Some(level))
}

async fn meet_and_finish(ctx: &Ctx, there: &mut Stream, link: LinkId) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let known = placed::meets(ctx, &crosspond, link)?.map(|meeting| meeting.sequence);
    let Ok(told) = there.ask(ctx, &Ask::Meeting { known }).await else {
        return hosted::reset(ctx, there.id).await;
    };
    hosted::finish(ctx, there.id).await?;
    let Told::Meeting(Some(met)) = told else {
        return Ok(());
    };
    let Meeting {
        height,
        header,
        meeting,
        proof,
    } = *met;
    let op = Op::Meets {
        link,
        height,
        header: Some(header),
        meeting,
        proof,
    };
    hosted::submit(ctx, &op).await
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
    let answered = answered(ctx, link)?;
    acks(ctx, link, peer, &ours, theirs, answered, still).await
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
            Ok(()) => return meet_and_finish(ctx, &mut there, link).await,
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

async fn delivery(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    theirs: &Link,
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
        return carded_delivery(ctx, link, peer, ours, theirs, unsent, cards).await;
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
    let header = carried(theirs, proof.height, proof.header);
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
    theirs: &Link,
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
    let header = carried(theirs, proof.height, proof.header);
    let deliver = |packets: Vec<Carded>| Op::DeliverCarded {
        link: peer,
        height: proof.height,
        header: header.clone(),
        low: proven_low.clone(),
        packets,
    };
    fitted(&ours.name, packets, deliver).map(Some)
}

async fn bring_pictures(
    ctx: &Ctx,
    there: &mut Stream,
    peer: LinkId,
    ours: &Link,
) -> Result<(), Error> {
    let mut after = None;
    loop {
        let Told::Waiting { waiting, next } = there.ask(ctx, &Ask::Waiting { after }).await? else {
            return Err(program::wrong_state(
                "the relay answered Waiting with another",
            ));
        };
        for op in pictures(ctx, &ours.name, peer, waiting).await? {
            land(ctx, there, op).await?;
        }
        let Some(next) = next else {
            return Ok(());
        };
        after = Some(next);
    }
}

async fn pictures(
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

async fn their_outbound(ctx: &Ctx, there: &mut Stream) -> Result<Vec<u64>, Error> {
    match there.ask(ctx, &Ask::Outbound).await? {
        Told::Outbound(still) => Ok(still),
        _ => Err(program::wrong_state(
            "the relay answered Outbound with another",
        )),
    }
}

async fn acks(
    ctx: &Ctx,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    theirs: &Link,
    answered: Vec<u64>,
    still: Vec<u64>,
) -> Result<Option<Op>, Error> {
    let seqs: Vec<u64> = answered
        .into_iter()
        .filter(|seq| still.contains(seq))
        .collect();
    if seqs.is_empty() {
        return Ok(None);
    }
    let rows = seqs
        .iter()
        .map(|seq| asked(settled_key(link, *seq), None))
        .collect();
    let proof = prove(ctx, rows).await?;
    let acks = settled(proof.found)?;
    if acks.is_empty() {
        return Ok(None);
    }
    let header = carried(theirs, proof.height, proof.header);
    let acked = |acks: Vec<ProvenAck>| Op::Acked {
        link: peer,
        acked: Acked {
            height: proof.height,
            header: header.clone(),
            acks,
        },
    };
    fitted(&ours.name, acks, acked).map(Some)
}

async fn land(ctx: &Ctx, there: &mut Stream, op: Op) -> Result<(), Error> {
    match there.ask(ctx, &Ask::Land(Box::new(op))).await? {
        Told::Landed(landed) => landed.map_err(program::kernel::error_from),
        _ => Err(program::wrong_state("the relay answered Land with another")),
    }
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
    let asked = Prove {
        program: program.clone(),
        rows: rows.clone(),
    };
    let (height, proved) = hosted::prove(ctx, &asked).await?;
    let mut found: Vec<Found> = proved.rows.into_iter().map(|row| row.found).collect();
    let back: Vec<(usize, u64)> = found
        .iter()
        .enumerate()
        .filter_map(|(at, found)| match found {
            Found::Before(end) => Some((at, *end)),
            _ => None,
        })
        .collect();
    if back.is_empty() {
        return Ok(Proof {
            height,
            header: proved.header,
            found,
        });
    }
    let paged = Prove {
        program,
        rows: back
            .iter()
            .map(|(at, end)| Asked {
                before: Some(*end),
                ..rows[*at].clone()
            })
            .collect(),
    };
    let (_, reproved) = hosted::prove(ctx, &paged).await?;
    for ((at, _), row) in back.iter().zip(reproved.rows) {
        found[*at] = row.found;
    }
    Ok(Proof {
        height,
        header: proved.header,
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

fn unsent(ctx: &Ctx, link: LinkId, next_in: u64) -> Result<Vec<Packet>, Error> {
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

pub fn carried(theirs: &Link, height: u64, header: Header) -> Option<Header> {
    let behind = theirs.header.is_none_or(|held| held < height);
    behind.then_some(header)
}

pub fn fitted<T>(network: &str, mut items: Vec<T>, op: impl Fn(Vec<T>) -> Op) -> Result<Op, Error>
where
    T: Clone,
{
    let most = max_packet(network);
    loop {
        let built = op(items.clone());
        let fits = abi::encode(&built).len() <= most;
        if fits {
            return Ok(built);
        }
        items.pop();
        if items.is_empty() {
            return Err(program::wrong_state(
                "one proof is past what a frame to the linked network carries",
            ));
        }
    }
}

pub(crate) fn relays_of(ctx: &Ctx, link: LinkId) -> Result<Vec<Relay>, Error> {
    placed::relays_of(ctx, &hosted::crosspond(ctx)?, link)
}

fn our_link(ctx: &Ctx, link: LinkId) -> Result<Link, Error> {
    placed::link(ctx, &hosted::crosspond(ctx)?, link)?
        .ok_or_else(|| program::wrong_state(format!("relays name link {link}, which is no link")))
}

fn outbound(ctx: &Ctx, link: LinkId, after: u64) -> Result<Vec<Packet>, Error> {
    let (owed, _) = placed::outbound(ctx, &hosted::crosspond(ctx)?, link, after, None)?;
    Ok(owed)
}

fn answered(ctx: &Ctx, link: LinkId) -> Result<Vec<u64>, Error> {
    let receipts = placed::receipts(ctx, &hosted::crosspond(ctx)?, link)?;
    Ok(receipts
        .into_iter()
        .filter(|receipt| receipt.result.is_some())
        .map(|receipt| receipt.seq)
        .collect())
}

fn low(ctx: &Ctx, link: LinkId) -> Result<Option<u64>, Error> {
    placed::low(ctx, &hosted::crosspond(ctx)?, link)
}
