//! The near end: on each head, for every link whose relays have an address, what this network owes
//! and its acks, proven and landed there, and, when no halo of ours has an address, what it is owed
//! fetched back; a link opened without a peer confirms the links paired with it there, or joins.
use abi::NetworkId;
use abi::prove::{Asked, Found, Prove};
use crosspond::{Genesis, placed};
use crosspond_contract::{
    Acked, Header, Link, LinkId, Op, Packet, Proven, ProvenAck, ProvenLow, Relay, Settled,
    commitment_key, halos_key, low_key, max_packet, opened_key, settled_key,
};
use program::{Ctx, Error};

use crate::hosted;
use crate::served::landable;
use crate::wire::{Ask, Meta, Paired, Stream, Told};

pub(crate) struct Proof {
    pub(crate) height: u64,
    pub(crate) header: Header,
    pub(crate) found: Vec<Found>,
}

pub(crate) async fn every_link(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut ran = Vec::new();
    let mut after = None;
    loop {
        let (links, next) = placed::relays(ctx, &crosspond, after)?;
        for (link, relays) in links {
            ran.push(relay(ctx, link, &relays).await);
        }
        let Some(next) = next else {
            return ran.into_iter().collect();
        };
        after = Some(next);
    }
}

async fn relay(ctx: &Ctx, link: LinkId, relays: &[Relay]) -> Result<(), Error> {
    let ours = our_link(ctx, link)?;
    let Some(peer) = ours.peer else {
        return confirm(ctx, link, &ours, relays).await;
    };
    let owed = outbound(ctx, link, 0)?;
    let answered = answered(ctx, link)?;
    let fetches = undialable(&placed::halos(ctx, &hosted::crosspond(ctx)?)?);
    let idle = owed.is_empty() && answered.is_empty() && !fetches;
    if idle {
        return Ok(());
    }
    let Some(mut there) = reach(ctx, &Meta::Link(peer), relays).await? else {
        if fetches {
            return Err(program::wrong_state(format!(
                "link {link}: neither end names a halo with an address, so no stream can open"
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
    let still: Vec<u64> = owed.iter().map(|packet| packet.seq).collect();
    let unsent = unsent(ctx, link, theirs.next_in)?;
    if let Some(op) = delivery(ctx, link, peer, &ours, &theirs, unsent).await? {
        land(ctx, &mut there, op).await?;
    }
    if !answered.is_empty() {
        let outstanding = their_outbound(ctx, &mut there).await?;
        let due = acks(ctx, link, peer, &ours, &theirs, answered, outstanding).await?;
        if let Some(op) = due {
            land(ctx, &mut there, op).await?;
        }
    }
    if fetches {
        fetch(ctx, &mut there, link, &ours, still).await?;
    }
    hosted::finish(ctx, there.id).await
}

async fn fetch(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    ours: &Link,
    still: Vec<u64>,
) -> Result<(), Error> {
    let asks = [
        Ask::Deliveries {
            theirs: Box::new(ours.clone()),
        },
        Ask::Acks {
            theirs: Box::new(ours.clone()),
            still,
        },
    ];
    for ask in asks {
        let Told::Due(due) = there.ask(ctx, &ask).await? else {
            return Err(program::wrong_state(
                "the relay answered a fetch with another",
            ));
        };
        let Some(op) = due else {
            continue;
        };
        if !landable(&op, link) {
            return Err(program::wrong_state(
                "the relay answered a fetch with an op for another link",
            ));
        }
        hosted::submit(ctx, &op).await?;
    }
    Ok(())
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
    delivery(ctx, link, peer, &ours, theirs, unsent).await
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
            "the linked network names no relay with an address, and pairing dials one",
        ));
    };
    let settled = match pairings(ctx, &mut there).await {
        Ok(paired) => paired_or_joined(ctx, &mut there, network, link, paired).await,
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

async fn paired_or_joined(
    ctx: &Ctx,
    there: &mut Stream,
    network: NetworkId,
    link: LinkId,
    paired: Vec<Paired>,
) -> Result<(), Error> {
    if paired.is_empty() {
        return join(ctx, there, network, link).await;
    }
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
    unsent: Vec<Packet>,
) -> Result<Option<Op>, Error> {
    if unsent.is_empty() {
        return Ok(None);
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

async fn reach(ctx: &Ctx, meta: &Meta, relays: &[Relay]) -> Result<Option<Stream>, Error> {
    let addressed = dialable(relays);
    if addressed.is_empty() {
        return Ok(None);
    }
    let meta = abi::encode(meta);
    let mut unreached = Vec::new();
    for relay in addressed {
        match hosted::open(ctx, &relay.key, Some(relay.at.as_str()), &meta).await {
            Ok(stream) => return Ok(Some(Stream::new(stream))),
            Err(error) => unreached.push(format!("{}: {}", relay.at, error.message)),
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
    let (again, reproved) = hosted::prove(ctx, &paged).await?;
    let moved = again != height;
    if moved {
        return Err(program::wrong_state(
            "the newest close moved while its rows were paged back; the next head tries again",
        ));
    }
    for ((at, _), row) in back.iter().zip(reproved.rows) {
        found[*at] = row.found;
    }
    Ok(Proof {
        height,
        header: proved.header,
        found,
    })
}

pub fn dialable(relays: &[Relay]) -> Vec<&Relay> {
    relays.iter().filter(|relay| !relay.at.is_empty()).collect()
}

pub fn undialable(halos: &[Relay]) -> bool {
    dialable(halos).is_empty()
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
