//! Closing a link ends all it holds, a page a block by itself: each packet owed and each blob asked
//! for is ended and its sender told, a program that watched the link is told, and the offers, cards
//! and hearing waits go. The closed row is proven to the other end, which closes its own end by it.
use ::program::{Error, ExecCtx, Reply as Wanted, code, wrong_state};
use abi::Refusal;

use super::{carriage, changed, link, open_link, peer_of, proving_root, put_link, steward, tell};
use crate::light;
use crate::state::{
    ASKED, CARDS, CLOSED, HEARING, JOINED, LinkRow, OFFERS, OPENED, OUTBOX, PORTS, RECORDING,
    UNTOLD, WAITING, WATCHES,
};
use crate::{Header, LinkId, MAX_PAGE, Op, StateProof, Status};

pub(crate) fn close(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    steward(ctx)?;
    let row = link(ctx, id)?;
    match row.closed {
        true => end(ctx, id),
        false => shut(ctx, id, row),
    }
}

pub(crate) fn closed_there(
    ctx: &ExecCtx,
    id: LinkId,
    height: u64,
    header: Option<Header>,
    proof: StateProof,
) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
    let peer = peer_of(id, &row)?;
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    light::closed(&root, peer, &proof)?;
    CLOSED.insert(ctx, &id);
    shut(ctx, id, row)
}

fn shut(ctx: &ExecCtx, id: LinkId, mut row: LinkRow) -> Result<(), Error> {
    row.closed = true;
    put_link(ctx, id, &row)?;
    OPENED.remove(ctx, &id);
    end(ctx, id)
}

pub(crate) fn watch(ctx: &ExecCtx, id: LinkId, port: String, told: Vec<u8>) -> Result<(), Error> {
    carriage::sent_by_port(ctx, &port)?;
    open_link(ctx, id)?;
    WATCHES.put(ctx, &(id, port), &told);
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let row = link(ctx, id)?;
    if !row.closed {
        return Err(wrong_state(format!(
            "link {id} to {} is open: only a closed link's work is ended",
            row.name
        )));
    }
    let told_by_us = row.peer.is_some() && !CLOSED.has(ctx, &id);
    if told_by_us {
        CLOSED.insert(ctx, &id);
        UNTOLD.insert(ctx, &id);
    }
    JOINED.remove(ctx, &id);
    for (role, from) in PORTS.all(ctx)? {
        let open: Vec<LinkId> = from.iter().copied().filter(|from| *from != id).collect();
        if open.len() == from.len() {
            continue;
        }
        match open.is_empty() {
            true => PORTS.remove(ctx, &role),
            false => PORTS.put(ctx, &role, &open),
        }
    }
    let page = u64::from(MAX_PAGE);
    let mut most = 0;
    let owed = OUTBOX.scan(ctx, OUTBOX.prefix_of(&id).limit(page))?;
    most = most.max(owed.len());
    for (key, packet) in owed {
        OUTBOX.remove(ctx, &key);
        CARDS.remove(ctx, &key);
        let closed = Refusal::new(
            code::WRONG_STATE,
            format!(
                "link {id} to {} closed before packet {}'s ack came back",
                row.name, packet.seq
            ),
        );
        tell(ctx, &packet, Err(closed))?;
        changed(ctx, id, packet.seq, Status::Closed);
    }
    carriage::index_asked(ctx)?;
    let asked = ASKED.scan(ctx, ASKED.prefix_of(&id).limit(page))?;
    most = most.max(asked.len());
    for (_, request) in asked {
        carriage::closed(ctx, request, &row.name)?;
    }
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&id).limit(page))?;
    most = most.max(waiting.len());
    for (key, _) in waiting {
        WAITING.remove(ctx, &key);
    }
    let offers = OFFERS.scan(ctx, OFFERS.prefix_of(&id).limit(page))?;
    most = most.max(offers.len());
    for (key, _) in offers {
        OFFERS.remove(ctx, &key);
    }
    let hearing = HEARING.scan(ctx, HEARING.prefix_of(&id).limit(page))?;
    most = most.max(hearing.len());
    for key in hearing {
        HEARING.remove(ctx, &key);
    }
    let recording = RECORDING.scan(ctx, RECORDING.prefix_of(&id).limit(page))?;
    most = most.max(recording.len());
    for (key, _) in recording {
        RECORDING.remove(ctx, &key);
    }
    let watches = WATCHES.scan(ctx, WATCHES.prefix_of(&id).limit(page))?;
    most = most.max(watches.len());
    for (key, told) in watches {
        WATCHES.remove(ctx, &key);
        if let Some(program) = ctx.env().roles.get(&key.1) {
            ctx.emit_raw(program.clone(), told, Wanted::Wanted);
        }
    }
    let more = most as u64 == page;
    match more {
        true => carry_on(ctx, id),
        false => Ok(()),
    }
}

fn carry_on(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let env = ctx.env();
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    let booked = scheduler_contract::Op::Schedule {
        height: env.height + 1,
        target: env.program.clone(),
        payload: abi::encode(&Op::End { link: id }),
    };
    ctx.emit(scheduler, &booked, Wanted::None);
    Ok(())
}
