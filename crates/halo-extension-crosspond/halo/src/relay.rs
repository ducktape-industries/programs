//! The near end: on each head, for every linked network with relays named, what this network owes
//! it, proven under the newest close and carried to one of its relays, and then the acks it is
//! owed.
use abi::NetworkId;
use abi::prove::{Asked, Found, Prove};
use abi::role::crosspond::{
    Acked, Header, Link, Op, Packet, Proven, ProvenAck, ProvenLow, Relay, Settled, commitment_key,
    low_key, max_packet, settled_key,
};
use crosspond::placed;
use program::{Ctx, Error};

use crate::hosted;
use crate::wire::{Ask, Stream, Told};

struct Proof {
    height: u64,
    header: Header,
    found: Vec<Found>,
}

pub(crate) async fn every_link(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let home = placed::home(ctx, &crosspond)?;
    let mut ran = Vec::new();
    let mut after = None;
    loop {
        let (links, next) = placed::relays(ctx, &crosspond, after)?;
        for (link, relays) in links {
            ran.push(relay(ctx, &home, &link, &relays).await);
        }
        let Some(next) = next else {
            return ran.into_iter().collect();
        };
        after = Some(next);
    }
}

async fn relay(
    ctx: &Ctx,
    home: &NetworkId,
    link: &NetworkId,
    relays: &[Relay],
) -> Result<(), Error> {
    let owed = outbound(ctx, link)?;
    let answered = answered(ctx, link)?;
    let idle = owed.is_empty() && answered.is_empty();
    if idle {
        return Ok(());
    }
    let ours = our_link(ctx, link)?;
    let mut there = reach(ctx, home, relays).await?;
    let theirs = match there.ask(ctx, &Ask::Link).await? {
        Told::Link(Some(row)) => row,
        Told::Link(None) => {
            return Err(program::wrong_state(
                "the linked network keeps no link to this one",
            ));
        }
        _ => return Err(program::wrong_state("the relay answered Link with another")),
    };
    let unsent = unsent(owed, theirs.next_in);
    if !unsent.is_empty() {
        deliver(ctx, &mut there, home, link, &ours, &theirs, unsent).await?;
    }
    if !answered.is_empty() {
        ack(ctx, &mut there, home, link, &ours, &theirs, answered).await?;
    }
    hosted::finish(ctx, there.id).await
}

async fn deliver(
    ctx: &Ctx,
    there: &mut Stream,
    home: &NetworkId,
    link: &NetworkId,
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
        from: *home,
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
    home: &NetworkId,
    link: &NetworkId,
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
        from: *home,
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

async fn reach(ctx: &Ctx, home: &NetworkId, relays: &[Relay]) -> Result<Stream, Error> {
    let mut unreached = Vec::new();
    for relay in relays {
        match hosted::open(ctx, &relay.key, &relay.at, home).await {
            Ok(stream) => return Ok(Stream::new(stream)),
            Err(error) => unreached.push(format!("{}: {}", relay.at, error.message)),
        }
    }
    Err(program::wrong_state(format!(
        "no relay of the linked network was reached: {}",
        unreached.join("; ")
    )))
}

async fn prove(ctx: &Ctx, rows: Vec<Asked>) -> Result<Proof, Error> {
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

pub(crate) fn relays_of(ctx: &Ctx, link: &NetworkId) -> Result<Vec<Relay>, Error> {
    placed::relays_of(ctx, &hosted::crosspond(ctx)?, link)
}

fn our_link(ctx: &Ctx, link: &NetworkId) -> Result<Link, Error> {
    placed::link(ctx, &hosted::crosspond(ctx)?, link)?
        .ok_or_else(|| program::wrong_state("a relay names a network not linked"))
}

fn outbound(ctx: &Ctx, link: &NetworkId) -> Result<Vec<Packet>, Error> {
    placed::outbound(ctx, &hosted::crosspond(ctx)?, link)
}

fn answered(ctx: &Ctx, link: &NetworkId) -> Result<Vec<u64>, Error> {
    let receipts = placed::receipts(ctx, &hosted::crosspond(ctx)?, link)?;
    Ok(receipts
        .into_iter()
        .filter(|receipt| receipt.result.is_some())
        .map(|receipt| receipt.seq)
        .collect())
}

fn low(ctx: &Ctx, link: &NetworkId) -> Result<Option<u64>, Error> {
    placed::low(ctx, &hosted::crosspond(ctx)?, link)
}
