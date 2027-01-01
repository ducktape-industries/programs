//! What the vault of an earlier version left: a computer that kept each value in a file. No code here
//! takes a value or a file off a computer, so this version lands on no network where a computer of
//! secrets' still has one. Where it lands, the rows kept for vaults and their slots go.
use ::program::{Error, ExecCtx, QueryCtx, Range, Reply, unexpected_reply, wrong_state};
use awaits_role::{Ends as _, WorkEnd};
use halo_contract::{Query as Halo, Reply as Halos, Slot};
use store::{KeyCodec, Map, Set};

use crate::ends::Work;
use crate::state::{Key, Name};
use crate::{AccountNumber, PageRequest, Stored, UNNUMBERED};

/// The computer a value lies on in a file, and its secret.
pub(crate) const HELD_BY: Set<(Key, AccountNumber, String)> = Set::new("b/");
/// The computer a value was sealed to that had not taken it, and its secret.
pub(crate) const STORED_FOR: Set<(Key, AccountNumber, String)> = Set::new("q/");
/// The computer that has a file to delete, and the value in it.
pub(crate) const DELETING: Set<(Key, AccountNumber, String, u64)> = Set::new("x/");
/// The value sealed to a computer that had not taken it, whose sender may await its number.
pub(crate) const STORED: Map<Name, Stored> = Map::new("p/");
pub(crate) const STORED_VALUE: Map<Name, u64> = Map::new("w/");

/// Every table of a vault's but STORED, whose rows go one by one.
pub(crate) const TABLES: &[&str] = &["h/", "b/", "v/", "l/", "q/", "w/", "x/"];

fn slot(ctx: &QueryCtx, node: &Key) -> Result<Option<Slot>, Error> {
    let asked = Halo::PlacedSlot {
        program: ctx.env().program.to_string(),
        node: node.clone(),
    };
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    match ctx.query(&halo, &asked)? {
        Halos::PlacedSlot(slot) => Ok(slot),
        other => Err(unexpected_reply(&halo, "PlacedSlot", &other)),
    }
}

/// The slot of a computer that `table`, which names one first in each row, still has a row of. One with
/// no slot took what it had with it.
fn left_in<K: KeyCodec>(
    ctx: &QueryCtx,
    table: &Set<K>,
    node: fn(K) -> Key,
) -> Result<Option<Slot>, Error> {
    let mut left = Range::prefix(table.prefix());
    while let Some(row) = table.scan(ctx, left.clone().limit(1))?.pop() {
        let node = node(row);
        let placed = slot(ctx, &node)?;
        if placed.is_some() {
            return Ok(placed);
        }
        let Some(past_it) = table.prefix_of(&node).end else {
            return Ok(None);
        };
        left.start = past_it;
    }
    Ok(None)
}

/// Refuses the landing while a computer still has a value or a file of one, which nothing would take
/// off it afterwards.
pub(crate) fn nothing_left(ctx: &QueryCtx) -> Result<(), Error> {
    let held = left_in(ctx, &HELD_BY, |(node, ..)| node)?;
    let with_a_value = match held {
        Some(slot) => Some(slot),
        None => left_in(ctx, &STORED_FOR, |(node, ..)| node)?,
    };
    if let Some(Slot { id, node, .. }) = with_a_value {
        return Err(wrong_state(format!(
            "this version of Secrets takes no value off a computer, and computer {} still has some, which would be lost. With that computer on, everyone who has a secret opens Secrets once, and their devices take the values over: then update again. The Secrets of before 29 December 2026 moves none: there, whoever made a secret keeps its value elsewhere, removes the secret, and makes it again after the update. Where that computer is gone for good, its values are too: take the slot of secrets off it (halo's Unplace, id {id}), and update again",
            abi::hex(&node)
        )));
    }
    match left_in(ctx, &DELETING, |(node, ..)| node)? {
        Some(Slot { id, node, .. }) => Err(wrong_state(format!(
            "this version of Secrets deletes no file off a computer, and computer {} still has files of values that were moved, replaced or removed, which would stay readable there. Turn that computer on, and it deletes them by itself: then update again. Where it is gone for good, take the slot of secrets off it (halo's Unplace, id {id}), and update again",
            abi::hex(&node)
        ))),
        None => Ok(()),
    }
}

/// Whoever awaits that a vault takes a value hears that it did not.
pub(crate) fn end_awaited(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let awaited = STORED.range(ctx, page)?;
    for (name, _) in awaited.items {
        let value = STORED_VALUE.get(ctx, &name)?.unwrap_or(UNNUMBERED);
        let gone = format!(
            "the value of {} was not taken: the computer it was sealed to runs no vault any more",
            name.1
        );
        ctx.end(&Work::Value(value), WorkEnd::failed(gone))?;
        STORED.remove(ctx, &name);
    }
    Ok(awaited.next)
}

/// Gives up the slot of each computer that ran a vault. A halo that lets no program do so refuses,
/// which comes back to `reply`, and the slot stands idle.
pub(crate) fn give_up_slots(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u32,
) -> Result<Option<Vec<u8>>, Error> {
    let asked = Halo::Nodes {
        after,
        limit: Some(limit),
    };
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let (nodes, next) = match ctx.query(&halo, &asked)? {
        Halos::Nodes { nodes, next, .. } => (nodes, next),
        other => return Err(unexpected_reply(&halo, "Nodes", &other)),
    };
    for node in nodes {
        if let Some(Slot { id, .. }) = slot(ctx, &node.key)? {
            let unplace = halo_contract::Op::Unplace { id };
            ctx.emit(halo.clone(), &unplace, Reply::Wanted);
        }
    }
    Ok(next)
}
