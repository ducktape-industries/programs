//! Closing a link ends all it holds, a page a block by itself: each packet owed and each blob asked
//! for is ended and its sender told, and the offers, cards and hearing waits go. That it closed is
//! announced at the link's address, and told each program an earlier build let watch it. The closed
//! row is proven to the other end, which closes its own end by it. A link closed before its other end
//! was known is untold until that end is, or its relay answers that it holds none.
//! `CloseAll` does so to every open link, one a block, booking itself until none is open and every
//! list of what a network may use here is forgotten. From its first block none of them counts.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, Reply as Wanted, code, wrong_state};
use abi::Refusal;

use super::{
    allowing, asking, carriage, connecting, link, note_open_links, open_link, open_links, over,
    put_link, reaching, steward, tell, unowed,
};
use crate::state::{
    AGAIN, ALLOWS, ASKED, AWAITED, CLOSED, CLOSING, HEARING, KNOCKS, LINKS, LinkRow, OFFERS,
    OPEN_TO, OPENED, OUTBOX, POSITION, RECORDING, RELAYS, REPEATED, REQUESTS, SAID_AWAY, STOOD,
    UNTOLD, WATCHES, WRITTEN, WRITTEN_AT, WROTE, written_now,
};
use crate::{LinkId, MAX_PAGE, Op, Position, Status};

const LISTS_A_BLOCK: usize = 8;

pub(crate) fn close(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    steward(ctx)?;
    let row = link(ctx, id)?;
    if row.closed {
        return end(ctx, id);
    }
    let network = row.network;
    shut(ctx, id, row)?;
    let is_last = open_links(ctx, network)?.is_empty();
    if !is_last {
        return Ok(());
    }
    let why = "this network closed the link before the other one had linked back";
    connecting::give_up(ctx, network, why)?;
    asking::dropped(ctx, network)?;
    allowing::forget(ctx, network)
}

/// The other network closed its end. What this one lets it use stands: its people say so themselves
/// where they want it no more.
pub(super) fn closed_there(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let row = link(ctx, id)?;
    if !row.closed {
        said_closed(ctx, id);
        shut(ctx, id, row)?;
    }
    tells_no_more(ctx, id)
}

/// The other end closed too, it holds no link paired with this one, or it is gone for good and no
/// relay of it is named to tell.
pub(super) fn tells_no_more(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    UNTOLD.remove(ctx, &id);
    pairs_no_more(ctx, id);
    forget_letters(ctx, id)
}

pub(crate) fn unpaired(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    carriage::our_halo(ctx)?;
    let row = link(ctx, id)?;
    if !row.closed {
        return Err(wrong_state(format!(
            "link {id} to {} is open: its relay joins where the other end holds no link for it",
            row.name
        )));
    }
    if let Some(peer) = row.peer {
        return Err(wrong_state(format!(
            "link {id} is paired with the other end's link {peer}, which is told that it closed"
        )));
    }
    tells_no_more(ctx, id)
}

const WHY: &str = "this network closes every link it has and makes no new one";

pub(crate) fn close_all(ctx: &ExecCtx) -> Result<(), Error> {
    let goes_on = ctx.sent_by_program(&ctx.env().program)?;
    if !goes_on {
        steward(ctx)?;
        CLOSING.put(ctx, &());
        POSITION.put(ctx, &Position::Shut);
        reaching::forget(ctx, WHY)?;
        connecting::forget(ctx, WHY)?;
        let waiting = KNOCKS.all(ctx)?.into_iter().map(|(network, _)| network);
        let asked = REQUESTS.all(ctx)?.into_iter().map(|(network, _)| network);
        for network in waiting.chain(asked).collect::<BTreeSet<_>>() {
            asking::dropped(ctx, network)?;
        }
    }
    let every_link_noted = note_open_links(ctx, u64::from(MAX_PAGE))?;
    let open = OPEN_TO.batch(ctx, None, 2)?.rows;
    if let Some(((_, id), ())) = open.first() {
        shut(ctx, *id, link(ctx, *id)?)?;
    }
    let lists = ALLOWS.batch(ctx, None, LISTS_A_BLOCK as u64 + 1)?.rows;
    for (network, _) in lists.iter().take(LISTS_A_BLOCK) {
        allowing::forget(ctx, *network)?;
    }
    let done = every_link_noted && open.len() < 2 && lists.len() <= LISTS_A_BLOCK;
    match done {
        true => {
            ctx.delete(CLOSING.key());
            Ok(())
        }
        false => super::given::book(ctx, &Op::CloseAll),
    }
}

fn said_closed(ctx: &ExecCtx, id: LinkId) {
    CLOSED.insert(ctx, &id);
    written_now(ctx, CLOSED.key(&id));
}

fn pairs_no_more(ctx: &ExecCtx, id: LinkId) {
    OPENED.remove(ctx, &id);
    WRITTEN_AT.remove(ctx, &OPENED.key(&id));
}

fn forget_letters(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    for (key, _) in WROTE.scan(ctx, WROTE.prefix_of(&id))? {
        WROTE.remove(ctx, &key);
    }
    carriage::is_written_again(ctx, id)?;
    SAID_AWAY.remove(ctx, &id);
    AGAIN.remove(ctx, &id);
    Ok(())
}

pub(super) fn shut(ctx: &ExecCtx, id: LinkId, mut row: LinkRow) -> Result<(), Error> {
    row.closed = true;
    put_link(ctx, id, &row)?;
    OPEN_TO.remove(ctx, &(row.network, id));
    if row.peer.is_none() {
        pairs_no_more(ctx, id);
    }
    WRITTEN.remove(ctx, &id);
    STOOD.remove(ctx, &id);
    REPEATED.remove(ctx, &id);
    forget_letters(ctx, id)?;
    crate::announced::closed(ctx, id, &row.name);
    end(ctx, id)
}

pub(crate) fn watch(ctx: &ExecCtx, id: LinkId, port: String, told: Vec<u8>) -> Result<(), Error> {
    carriage::sent_by_port(ctx, &port)?;
    open_link(ctx, id)?;
    WATCHES.put(ctx, &(id, port), &told);
    Ok(())
}

fn asks_or_tells(ctx: &ExecCtx, id: LinkId, peer: Option<LinkId>) -> Result<(), Error> {
    let untold = match peer {
        Some(_) => !CLOSED.has(ctx, &id),
        None => (RELAYS.get(ctx, &id)?).is_some_and(|relays| !relays.is_empty()),
    };
    if !untold {
        return Ok(());
    }
    if peer.is_some() {
        said_closed(ctx, id);
    }
    UNTOLD.insert(ctx, &id);
    Ok(())
}

/// A page of the links closed by a build that wrote no `closed/<link>`, each ended as a close ends it.
pub(crate) fn end_older(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = LINKS.batch(ctx, moves::row(after).as_deref(), limit)?;
    for (id, row) in page.rows {
        let is_unsaid = row.closed && row.peer.is_some() && !CLOSED.has(ctx, &id);
        if is_unsaid {
            end(ctx, id)?;
        }
    }
    Ok(page.next)
}

pub(crate) fn end(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let row = link(ctx, id)?;
    if !row.closed {
        return Err(wrong_state(format!(
            "link {id} to {} is open: only a closed link's work is ended",
            row.name
        )));
    }
    asks_or_tells(ctx, id, row.peer)?;
    let page = u64::from(MAX_PAGE);
    let mut most = 0;
    let owed = OUTBOX.scan(ctx, OUTBOX.prefix_of(&id).limit(page))?;
    most = most.max(owed.len());
    for (key, packet) in owed {
        unowed(ctx, &key);
        let closed = Refusal::new(
            code::WRONG_STATE,
            format!(
                "link {id} to {} closed before packet {}'s ack came back",
                row.name, packet.seq
            ),
        );
        tell(ctx, &packet, Err(closed))?;
        over(ctx, id, &packet, Status::Closed)?;
    }
    carriage::index_asked(ctx)?;
    let asked = ASKED.scan(ctx, ASKED.prefix_of(&id).limit(page))?;
    most = most.max(asked.len());
    for (_, request) in asked {
        carriage::closed(ctx, request, &row.name)?;
    }
    let waiting = AWAITED.scan(ctx, AWAITED.prefix_of(&id).limit(page))?;
    most = most.max(waiting.len());
    for (key, _) in waiting {
        AWAITED.remove(ctx, &key);
    }
    most = most.max(super::given::forget(ctx, id, page)?);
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
    most = most.max(super::ends::closed(ctx, id, &row.name, page)?);
    let more = most as u64 == page;
    match more {
        true => super::given::book(ctx, &Op::End { link: id }),
        false => Ok(()),
    }
}
