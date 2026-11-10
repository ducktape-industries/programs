//! The near end: on each head, for every link with relays named, what this network owes the other
//! end, proven under the newest close and carried to one of its relays, and then the acks it is
//! owed; a link opened without a peer asks the other end for the links that paired with it and
//! confirms each (only the one pinning this network's keys takes), or, with none, joins there.
use abi::NetworkId;
use abi::prove::{Asked, Found, Prove};
use abi::role::crosspond::{
    Acked, Header, Link, LinkId, Op, Packet, Proven, ProvenAck, ProvenLow, Relay, Settled,
    commitment_key, halos_key, low_key, max_packet, opened_key, settled_key,
};
use crosspond::{Genesis, placed};
use program::{Ctx, Error};

use crate::hosted;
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
    let owed = outbound(ctx, link)?;
    let answered = answered(ctx, link)?;
    let idle = owed.is_empty() && answered.is_empty();
    if idle {
        return Ok(());
    }
    let mut there = reach(ctx, &Meta::Link(peer), relays).await?;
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
    let unsent = unsent(owed, theirs.next_in);
    if !unsent.is_empty() {
        deliver(ctx, &mut there, link, peer, &ours, &theirs, unsent).await?;
    }
    if !answered.is_empty() {
        ack(ctx, &mut there, link, peer, &ours, &theirs, answered).await?;
    }
    hosted::finish(ctx, there.id).await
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
    let mut there = reach(ctx, &pairing, relays).await?;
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
        let _ = hosted::submit(ctx, &confirm).await;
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
        epoch_length: Some(epoch_length),
    }) = placed::genesis(ctx, &crosspond)?
    else {
        return Ok(());
    };
    let Some(opened) = placed::opened(ctx, &crosspond, link)? else {
        return Ok(());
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

async fn deliver(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    theirs: &Link,
    unsent: Vec<Packet>,
) -> Result<(), Error> {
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
        return Ok(());
    }
    let header = carried(theirs, proof.height, proof.header);
    let deliver = |packets: Vec<Proven>| Op::DeliverProven {
        link: peer,
        height: proof.height,
        header: header.clone(),
        low: proven_low.clone(),
        packets,
    };
    let op = fitted(&ours.name, packets, deliver)?;
    land(ctx, there, op).await
}

async fn ack(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    peer: LinkId,
    ours: &Link,
    theirs: &Link,
    answered: Vec<u64>,
) -> Result<(), Error> {
    let still = match there.ask(ctx, &Ask::Outbound).await? {
        Told::Outbound(still) => still,
        _ => {
            return Err(program::wrong_state(
                "the relay answered Outbound with another",
            ));
        }
    };
    let seqs: Vec<u64> = answered
        .into_iter()
        .filter(|seq| still.contains(seq))
        .collect();
    if seqs.is_empty() {
        return Ok(());
    }
    let rows = seqs
        .iter()
        .map(|seq| asked(settled_key(link, *seq), None))
        .collect();
    let proof = prove(ctx, rows).await?;
    let acks = settled(proof.found)?;
    if acks.is_empty() {
        return Ok(());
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
    let op = fitted(&ours.name, acks, acked)?;
    land(ctx, there, op).await
}

async fn land(ctx: &Ctx, there: &mut Stream, op: Op) -> Result<(), Error> {
    match there.ask(ctx, &Ask::Land(Box::new(op))).await? {
        Told::Landed(landed) => landed.map_err(program::kernel::error_from),
        _ => Err(program::wrong_state("the relay answered Land with another")),
    }
}

async fn reach(ctx: &Ctx, meta: &Meta, relays: &[Relay]) -> Result<Stream, Error> {
    let meta = abi::encode(meta);
    let mut unreached = Vec::new();
    for relay in relays {
        let addressed = !relay.at.is_empty();
        let at = addressed.then_some(relay.at.as_str());
        match hosted::open(ctx, &relay.key, at, &meta).await {
            Ok(stream) => return Ok(Stream::new(stream)),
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

fn asked(key: Vec<u8>, value: Option<Vec<u8>>) -> Asked {
    Asked {
        key,
        value,
        before: None,
    }
}

pub fn unsent(owed: Vec<Packet>, next_in: u64) -> Vec<Packet> {
    owed.into_iter()
        .filter(|packet| packet.seq >= next_in)
        .collect()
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

fn outbound(ctx: &Ctx, link: LinkId) -> Result<Vec<Packet>, Error> {
    placed::outbound(ctx, &hosted::crosspond(ctx)?, link)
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
