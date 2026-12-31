//! Rows a linked network proved, each taken by its kind: the packets it owes here with the cards of
//! the accounts they carry, the acks of those sent there, what it reads and speaks, where its nodes
//! meet, which halos relay for it, what it lets this network use and where its end of the link stands
//! or that it closed. A row or field added after this build is passed over.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, code, invalid};
use abi::open::Open;
use borsh::BorshDeserialize;

use super::carriage::heard;
use super::{
    advertise, allowing, closing, given, link, lowered, not_yet, open_link, open_or_untold, over,
    peer_of, proving_root, prune, stand_as, standing, take, tell, unowed,
};
use crate::light;
use crate::state::{LINKS, LinkRow, OUTBOX, RECEIPTS, REPEATED, REPORTED, TAKEN};
use crate::{
    Allows, Cards, Crossing, HomeCard, LinkId, Op, Packet, People, Place, Row, Rows, Settled,
    Status, Taken,
};

pub(super) struct Taking {
    pub(super) packet: Packet,
    pub(super) digest: [u8; 32],
    pub(super) people: People,
}

pub(crate) fn read<T: BorshDeserialize>(place: &Place, value: &[u8]) -> Result<T, Error> {
    abi::open::read(value).ok_or_else(|| {
        invalid(format!(
            "{place} is written in a form this network doesn't read"
        ))
    })
}

pub(crate) fn older(ctx: &ExecCtx, id: LinkId, op: &Op) -> Result<(), Error> {
    let peer = link(ctx, id)?.peer.unwrap_or_default();
    match crate::older::rows(op, peer) {
        Some((_, said)) => rows(ctx, id, said),
        None => Err(invalid("the op carries no proven rows")),
    }
}

pub(crate) fn rows(ctx: &ExecCtx, id: LinkId, sent: Rows) -> Result<(), Error> {
    let Rows {
        height,
        header,
        rows,
    } = sent;
    let known: Vec<(Place, Row)> = (rows.into_iter())
        .filter_map(|row| Some((Place::of(&row.key)?, row)))
        .collect();
    let is_ack = |place: &Place| matches!(place, Place::Settled { .. });
    let acks_alone = (known.iter()).all(|(place, _)| is_ack(place));
    let closed_takes = (known.iter()).all(|(place, _)| is_ack(place) || place.of_an_end());
    let carries_or_reads =
        (known.iter()).any(|(place, _)| matches!(place, Place::Packet { .. } | Place::Reads));
    let mut row = match (acks_alone, closed_takes) {
        (true, _) => link(ctx, id)?,
        (false, true) => open_or_untold(ctx, id)?,
        (false, false) => open_link(ctx, id)?,
    };
    for (place, _) in &known {
        ours(id, &row, place)?;
    }
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    let mut packets = Vec::new();
    let mut acked = false;
    let mut closed = false;
    let mut allows: Option<Allows> = None;
    let mut reported = TAKEN.get(ctx, &id)?.and_then(|held| held.reported);
    for (place, proven) in known {
        let Row { key, value, proof } = proven;
        light::held(&root, &key, &value, &proof, &place)?;
        match &place {
            Place::Packet { seq, .. } => packets.push(packet(ctx, id, &place, *seq, value)?),
            Place::Cards { seq, .. } => {
                let cards: Cards = read(&place, &value)?;
                let person =
                    |(account, card): (_, HomeCard)| (account, Open::of(&Crossing::from(card)));
                beside(&mut packets, *seq, cards.into_iter().map(person).collect());
            }
            Place::People { seq, .. } => beside(&mut packets, *seq, read(&place, &value)?),
            Place::Low { n, .. } => prune(ctx, id, *n)?,
            Place::Settled { seq, .. } => {
                acked = true;
                ack(ctx, id, &place, *seq, read(&place, &value)?)?;
            }
            Place::Taken { .. } => {
                reported = report(ctx, id, height, read(&place, &value)?)?.or(reported);
            }
            Place::Reads => standing::reads(ctx, id, read(&place, &value)?)?,
            Place::Meeting => standing::met(ctx, id, read(&place, &value)?)?,
            Place::Halos => standing::relayed(ctx, id, height, read(&place, &value)?)?,
            Place::Closed { .. } => closed = true,
            Place::Spoken { role } => heard(ctx, id, role, height, read(&place, &value)?)?,
            Place::Allows { network } => {
                if *network != crate::queries::home(ctx)? {
                    return Err(invalid(
                        "the other network proves what it lets a third one use, not this one",
                    ));
                }
                allows = Some(read(&place, &value)?);
            }
            Place::Carriage { .. } => {}
        }
    }
    let taken = next(ctx, id, &mut row, packets)?;
    LINKS.put(ctx, &id, &row);
    if acked {
        lowered(ctx, id, row.next_out)?;
    }
    if let Some(allows) = allows.filter(|_| !row.closed & !closed) {
        allowing::heard(ctx, row.network, height, allows)?;
    }
    stand_as(ctx, id, &row, reported)?;
    if carries_or_reads {
        advertise(ctx)?;
    }
    let mut came = BTreeSet::new();
    for taking in taken {
        take(ctx, id, peer_of(id, &row)?, &row.name, taking, &mut came)?;
    }
    match closed {
        true => closing::closed_there(ctx, id),
        false => Ok(()),
    }
}

fn ours(id: LinkId, row: &LinkRow, place: &Place) -> Result<(), Error> {
    let Some(theirs) = place.link() else {
        return Ok(());
    };
    let peer = peer_of(id, row)?;
    if theirs != peer {
        return Err(invalid(format!(
            "{place} is over link {theirs} of the other network, and link {id}'s other end is {peer}"
        )));
    }
    Ok(())
}

fn packet(
    ctx: &ExecCtx,
    id: LinkId,
    place: &Place,
    seq: u64,
    value: Vec<u8>,
) -> Result<Taking, Error> {
    let packet: Packet = read(place, &value)?;
    let sent_here = (packet.destination, packet.seq) == (id, seq);
    if !sent_here {
        return Err(invalid(format!(
            "{place} is for link {} as packet {}, not for link {id}",
            packet.destination, packet.seq
        )));
    }
    Ok(Taking {
        packet,
        digest: ctx.sha256(value),
        people: People::new(),
    })
}

fn beside(packets: &mut [Taking], seq: u64, people: People) {
    let carrying = packets.iter_mut().find(|taking| taking.packet.seq == seq);
    if let Some(taking) = carrying {
        taking.people = people;
    }
}

fn ack(ctx: &ExecCtx, id: LinkId, place: &Place, seq: u64, settled: Settled) -> Result<(), Error> {
    let key = (id, seq);
    let Some(stood) = ctx.get(OUTBOX.key(&key)) else {
        return Ok(());
    };
    let owed: Packet = read(place, &stood)?;
    let answers = (settled.source, settled.seq) == (id, seq);
    if !answers {
        return Err(invalid(format!(
            "the ack of packet {seq} settles packet {} sent over link {}, not over link {id}",
            settled.seq, settled.source
        )));
    }
    if settled.packet != ctx.sha256(stood) {
        return Err(invalid(format!(
            "the ack of packet {seq} settles another packet than the one owed"
        )));
    }
    if settled.result.is_ok() {
        given::took(ctx, id, seq)?;
    }
    unowed(ctx, &key);
    tell(ctx, &owed, settled.result.clone())?;
    over(ctx, id, &owed, Status::Done(settled.result))
}

fn report(ctx: &ExecCtx, id: LinkId, height: u64, taken: Taken) -> Result<Option<u64>, Error> {
    let before = REPORTED.get(ctx, &id)?;
    let newer = before.as_ref().is_none_or(|(kept, _)| height > *kept);
    if !newer {
        return Ok(None);
    }
    let at = taken.at;
    let says_nothing_new = before.is_some_and(|(_, before)| {
        let of_now = Taken {
            epoch: taken.epoch,
            header: taken.header,
            ..before
        };
        of_now == taken
    });
    if says_nothing_new {
        REPEATED.insert(ctx, &id);
    }
    REPORTED.put(ctx, &id, &(height, taken));
    Ok(Some(at))
}

fn next(
    ctx: &ExecCtx,
    id: LinkId,
    row: &mut LinkRow,
    packets: Vec<Taking>,
) -> Result<Vec<Taking>, Error> {
    let in_order = packets.is_sorted_by(|one, next| one.packet.seq < next.packet.seq);
    if !in_order {
        return Err(invalid("the packets are out of sequence order"));
    }
    let mut taken = Vec::new();
    for taking in packets {
        let seq = taking.packet.seq;
        match seq.cmp(&row.next_in) {
            std::cmp::Ordering::Less => {
                if !RECEIPTS.has(ctx, &(id, seq)) {
                    return Err(Error::new(
                        code::DUPLICATE,
                        format!(
                            "packet {seq} from {} was taken, and {} holds its ack",
                            row.name, row.name
                        ),
                    ));
                }
            }
            std::cmp::Ordering::Greater => {
                return Err(not_yet(format!(
                    "packet {seq} from {} is ahead of packet {}: deliver that one first",
                    row.name, row.next_in
                )));
            }
            std::cmp::Ordering::Equal => {
                row.next_in = seq.checked_add(1).ok_or_else(|| {
                    Error::new(
                        code::EXHAUSTED,
                        "the link has taken its last sequence number",
                    )
                })?;
                taken.push(taking);
            }
        }
    }
    Ok(taken)
}
