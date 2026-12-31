//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx, Range, wrong_state};
use messaging_protocol::Op as Wire;
use moves::Move;
use protocol::Protocol as _;

use crate::finding::{ARCHIVED_BY_NAME, ARCHIVED_NOTED, BY_NAME, NOTED};
use crate::state::{JoinWalk, OPENED, OPENED_NOTED};
use crate::workspace::register_existing_page;
use crate::{Op, PageRequest, networks, old_seats, people, shown, whose};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const ASKS: &[&str] = &[hierarchy_trait::NAME, subscriptions_trait::NAME];

/// How far the walks that seated everyone in the rooms from before seats, and took some back, got.
const SEATING: &[&str] = &["joined-everyone", "unjoined-revoked", "unjoined-uninvolved"];

/// Where an early build kept what is said in rooms itself, and how far it had been handed over: the
/// hand-over left none of these.
const OLD_MESSAGES: [&[u8]; 27] = [
    b"head/",
    b"emoji/",
    b"notices/",
    b"saved/",
    b"sealed-reader/",
    b"mls-device-key-package/",
    b"mls-device-room/",
    b"room-word/",
    b"mls-key-package/",
    b"reply/",
    b"answered/",
    b"participant/",
    b"posted/",
    b"mentioned/",
    b"lease/",
    b"root/",
    b"attached/",
    b"posted-in/",
    b"open-ask/",
    b"ask-thread/",
    b"waiting-since/",
    b"answers/",
    b"place-watcher/",
    b"posted-in-filled",
    b"index-built",
    b"mls-swept",
    b"handed-through",
];

/// What it kept there of each room, which was handed over with the room's messages: a row left is of a
/// room where nothing had been said, and nobody reads it.
const OF_SILENT_ROOMS: &[&str] = &[
    "stored/",
    "message-id/",
    "client/",
    "reaction/",
    "listener/",
    "listening/",
    "watcher/",
    "watching/",
    "word/",
    "saved-at/",
    "room-epoch/",
    "wrap/",
    "sealed-body/",
    "mls-body/",
    "mls-group/",
    "mls-commit/",
    "mls-welcome/",
];

pub(crate) const NAME_ROWS_A_PAGE: usize = 100;

pub(crate) const MOVES: &[Move] = &[
    Move::new(
        "rooms in the workspace, told of again as one ends",
        |ctx, after| register_existing_page(ctx, page(after, 50)),
    ),
    Move::new("rooms not archived", |ctx, _| {
        Ok(moves::more(crate::opened::note_page(ctx, 100)?))
    })
    .whole_at(OPENED_NOTED.table(), |ctx| {
        OPENED_NOTED.put(ctx, &JoinWalk::Done)
    })
    .refilling(&[OPENED.table()]),
    Move::new("rooms by every part of their name", |ctx, _| {
        Ok(moves::more(!crate::finding::note_page(ctx, 50)?))
    })
    .whole_at(NOTED.table(), |ctx| NOTED.begun(ctx))
    .refilling(&[BY_NAME.table()]),
    Move::new("archived rooms by every part of their name", |ctx, _| {
        let is_whole = crate::finding::note_archived_page(ctx, NAME_ROWS_A_PAGE)?;
        Ok(moves::more(!is_whole))
    })
    .whole_at(ARCHIVED_NOTED.table(), |ctx| ARCHIVED_NOTED.begun(ctx))
    .refilling(&[ARCHIVED_BY_NAME.table()]),
    Move::new(
        "mark of rooms by the words of their name let go",
        |ctx, after| Ok(moves::clear(ctx, &["by-name-noted"], after, 50)),
    )
    .out_of(&["by-name-noted"]),
    Move::new("rooms by whose list shows them", |ctx, _| {
        Ok(moves::more(!shown::note_page(ctx, 50)?))
    })
    .whole_at(shown::NOTED.table(), |ctx| shown::NOTED.begun(ctx))
    .refilling(&[shown::SHOWN.table()]),
    Move::new("rooms handed to another owner", |ctx, after| {
        whose::page(ctx, after, 50)
    })
    .refilling(&[whose::HANDED_TO.table()]),
    Move::new(
        "what was kept of rooms nothing was said in let go",
        |ctx, after| Ok(moves::clear(ctx, OF_SILENT_ROOMS, after, 50)),
    )
    .out_of(OF_SILENT_ROOMS),
    Move::new("seating walks let go", |ctx, after| {
        Ok(moves::clear(ctx, SEATING, after, 50))
    })
    .out_of(SEATING),
    Move::new("a copy of a linked file for each message", |ctx, after| {
        crate::arriving::give_each_message_its_copies(ctx, after, 100)
    })
    .into(&[crate::arriving::COPIES.table()])
    .out_of(&[crate::arriving::COPIES_ALL_SHARED.prefix()]),
    Move::new(
        "seats under the id of another network let go",
        |ctx, after| old_seats::let_go(ctx, after, 100),
    ),
    Move::new("people who sit in each room", |ctx, _| {
        Ok(moves::more(!people::note_page(ctx, 100)?))
    })
    .whole_at(people::NOTED.table(), |ctx| people::NOTED.begun(ctx))
    .refilling(&[people::SEATED.table()]),
    Move::new("networks that write directly, by their id", |ctx, _| {
        named_write_directly(ctx)?;
        Ok(moves::more(false))
    })
    .into(&[networks::WRITE_DIRECTLY.table()]),
];

/// Earlier builds let each network named for messages write directly, and kept no word of it.
fn named_write_directly(ctx: &ExecCtx) -> Result<(), Error> {
    if crosspond_trait::seated(ctx).is_none() {
        return Ok(());
    }
    for network in crosspond_contract::lets::named_for(ctx, Wire::ROLE)? {
        networks::WRITE_DIRECTLY.insert(ctx, &network);
    }
    Ok(())
}

/// Refuses this code on a network whose chat still keeps messages: the one it runs hands them over
/// first, and none is lost.
fn holds_no_messages(ctx: &ExecCtx) -> Result<(), Error> {
    for prefix in OLD_MESSAGES {
        let first = ctx.scan(Range::prefix(prefix).limit(1));
        if !first.is_empty() {
            return Err(wrong_state(
                "Chat still keeps messages itself here. Take the version before this one first: it \
                 hands them over, and none is lost.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    holds_no_messages(ctx)?;
    crate::sealing::register(ctx)?;
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    networks::hear_of_networks(ctx)?;
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
