//! What a vault of an earlier version still keeps: values readable in a node's folder, and values
//! sealed to a node that had not taken them. No value comes to a vault any more. The node's code
//! seals each to its readers as they come to keep a key (`Moved`), deletes the file once the owner
//! has a copy (`Deleted`), and has its slot taken away once nothing is left there. Each value has a
//! number, so a late word about one never moves another.
use ::program::{
    Cause, Error, ExecCtx, QueryCtx, Reply, not_found, unauthorized, unexpected_reply,
};
use awaits_contract::{Ends as _, WorkEnd};
use halo_contract::{Query as Halo, Reply as Halos, Slot};

use crate::copies::{has_one, moved_in};
use crate::ends::Work;
use crate::following::PAGE;
use crate::noticed::{self, Why};
use crate::state::{
    DELETING, HELD, HELD_BY, HELD_VALUE, HOLDERS, Key, Name, READERS, STORED, STORED_FOR,
    STORED_VALUE, VALUES,
};
use crate::{
    MovedCopy, Op, PageRequest, PageResponse, Stored, UNNUMBERED, ValueRef, WaitingValue, keys,
};

const LEFT: &str = "the node it was sealed to runs no vault any more";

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

fn value_held(ctx: &QueryCtx, name: &Name) -> Result<Option<(Key, u64)>, Error> {
    let Some(node) = HELD.get(ctx, name)? else {
        return Ok(None);
    };
    let value = HELD_VALUE.get(ctx, name)?.unwrap_or(UNNUMBERED);
    Ok(Some((node, value)))
}

fn waiting(ctx: &QueryCtx, name: &Name) -> Result<Option<(Stored, u64)>, Error> {
    let Some(kept) = STORED.get(ctx, name)? else {
        return Ok(None);
    };
    let value = STORED_VALUE.get(ctx, name)?.unwrap_or(UNNUMBERED);
    Ok(Some((kept, value)))
}

fn newest(ctx: &QueryCtx, name: &Name) -> Result<Option<(Key, u64)>, Error> {
    match waiting(ctx, name)? {
        Some((kept, value)) => Ok(Some((kept.node, value))),
        None => value_held(ctx, name),
    }
}

/// The number of the value a vault still has to move out.
pub(crate) fn value_left(ctx: &QueryCtx, name: &Name) -> Result<Option<u64>, Error> {
    Ok(newest(ctx, name)?.map(|(_, value)| value))
}

/// The node with a file of one of the secret's values in its folder.
pub(crate) fn plain_on(ctx: &QueryCtx, name: &Name) -> Result<Option<Key>, Error> {
    if let Some(node) = HELD.get(ctx, name)? {
        return Ok(Some(node));
    }
    for node in HOLDERS.range(ctx, &PageRequest::first(PAGE))?.items {
        let files = DELETING.prefix_of(&(node.clone(), name.0, name.1.clone()));
        if !DELETING.scan(ctx, files.limit(1))?.is_empty() {
            return Ok(Some(node));
        }
    }
    Ok(None)
}

fn noted(ctx: &ExecCtx, node: &Key) -> Result<(), Error> {
    let first = PageRequest::first(1);
    let holds = !HELD_BY.range_of(ctx, node, &first)?.items.is_empty();
    let awaits = !STORED_FOR.range_of(ctx, node, &first)?.items.is_empty();
    let deletes = !DELETING.range_of(ctx, node, &first)?.items.is_empty();
    match holds | awaits | deletes {
        true => HOLDERS.insert(ctx, node),
        false => HOLDERS.remove(ctx, node),
    }
    Ok(())
}

fn delete(ctx: &ExecCtx, name: &Name, node: &Key, value: u64) -> Result<(), Error> {
    DELETING.insert(ctx, &(node.clone(), name.0, name.1.clone(), value));
    noted(ctx, node)
}

fn unhold(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    let Some((node, value)) = value_held(ctx, name)? else {
        return Ok(());
    };
    HELD.remove(ctx, name);
    HELD_VALUE.remove(ctx, name);
    HELD_BY.remove(ctx, &(node.clone(), name.0, name.1.clone()));
    delete(ctx, name, &node, value)
}

fn unwait(ctx: &ExecCtx, name: &Name, why: WorkEnd) -> Result<(), Error> {
    let Some((kept, value)) = waiting(ctx, name)? else {
        return Ok(());
    };
    STORED.remove(ctx, name);
    STORED_VALUE.remove(ctx, name);
    STORED_FOR.remove(ctx, &(kept.node.clone(), name.0, name.1.clone()));
    ctx.end(&Work::Value(value), why)?;
    delete(ctx, name, &kept.node, value)
}

fn let_go(ctx: &ExecCtx, name: &Name, why: WorkEnd) -> Result<(), Error> {
    unhold(ctx, name)?;
    unwait(ctx, name, why)
}

/// A value its owner put takes the place of any that a vault still has.
pub(crate) fn replaced(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    let replaced = format!("a newer value of {} took the place of this one", name.1);
    let_go(ctx, name, WorkEnd::withdrawn(replaced))
}

pub(crate) fn removed(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    let removed = format!("the secret {} was removed", name.1);
    let_go(ctx, name, WorkEnd::withdrawn(removed))
}

/// Whether nobody waits for the file of a value any more: its owner has a copy, whose devices bring
/// the other readers theirs, or the owner never can have one and each reader who could has.
fn is_out(ctx: &QueryCtx, name: &Name, value: u64) -> Result<bool, Error> {
    let waits = |account| match has_one(ctx, name, account, value)? {
        true => Ok::<_, Error>(false),
        false => keys::may_come(ctx, account),
    };
    if has_one(ctx, name, name.0, value)? {
        return Ok(true);
    }
    if waits(name.0)? {
        return Ok(false);
    }
    let readers = READERS.range_of(ctx, name, &PageRequest::first(PAGE))?;
    for (_, _, account) in readers.items {
        if waits(account)? {
            return Ok(false);
        }
    }
    Ok(readers.next.is_none())
}

/// Lets a vault's file of a value go once copies of it came and nobody waits for more.
pub(crate) fn let_go_once_out(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    let Some(value) = value_left(ctx, name)? else {
        return Ok(());
    };
    let came = VALUES.get(ctx, name)?.map(|value| value.number);
    let has_copies = came == Some(value);
    if !has_copies {
        return Ok(());
    }
    if !is_out(ctx, name, value)? {
        return Ok(());
    }
    let moved = format!("the value of {} is sealed to its readers", name.1);
    let_go(ctx, name, WorkEnd::done(moved))?;
    noticed::to_change(ctx, name, Why::WasInVault)
}

pub(crate) fn moved(
    ctx: &ExecCtx,
    name: Name,
    value: u64,
    copies: Vec<MovedCopy>,
) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    if newest(ctx, &name)? != Some((node, value)) {
        return Ok(());
    }
    moved_in(ctx, &name, value, copies)?;
    let_go_once_out(ctx, &name)
}

fn lost(ctx: &ExecCtx, name: &Name, node: &Key, value: Option<u64>) -> Result<(), Error> {
    let is_of = |(at, number): (Key, u64)| {
        let is_it = value.is_none_or(|value| value == number);
        is_it & (at == *node)
    };
    if value_held(ctx, name)?.is_some_and(is_of) {
        unhold(ctx, name)?;
    }
    let awaited = waiting(ctx, name)?.map(|(kept, value)| (kept.node, value));
    if awaited.is_some_and(is_of) {
        let left = format!("the value of {} was not taken: {LEFT}", name.1);
        unwait(ctx, name, WorkEnd::failed(left))?;
    }
    Ok(())
}

pub(crate) fn dropped(ctx: &ExecCtx, values: Vec<ValueRef>) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    for ValueRef { owner, name, value } in values {
        lost(ctx, &(owner, name), &node, Some(value))?;
    }
    Ok(())
}

pub(crate) fn left(ctx: &ExecCtx, node: Key) -> Result<(), Error> {
    if slot(ctx, &node)?.is_some() {
        return Ok(());
    }
    let page = PageRequest::first(PAGE);
    let held = HELD_BY.range_of(ctx, &node, &page)?.items;
    let awaited = STORED_FOR.range_of(ctx, &node, &page)?.items;
    for (_, owner, name) in held.into_iter().chain(awaited) {
        lost(ctx, &(owner, name), &node, None)?;
    }
    for value in DELETING.range_of(ctx, &node, &page)?.items {
        DELETING.remove(ctx, &value);
    }
    noted(ctx, &node)?;
    let told_by_halo = matches!(ctx.env().cause, Cause::Scheduled { .. });
    let goes_on = told_by_halo && HOLDERS.has(ctx, &node);
    match goes_on {
        true => scheduler_contract::again_next_block(ctx, &Op::Lost { node, limit: PAGE }),
        false => Ok(()),
    }
}

pub(crate) fn looked_at_again(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let holders = HOLDERS.range(ctx, page)?;
    for node in holders.items {
        scheduler_contract::again_next_block(ctx, &Op::Lost { node, limit: PAGE })?;
    }
    Ok(holders.next)
}

pub(crate) fn deleted(ctx: &ExecCtx, node: Key, values: Vec<ValueRef>) -> Result<(), Error> {
    let itself = ctx.env().signer()? == node;
    let slot = slot(ctx, &node)?;
    let may_say = itself | slot.is_none();
    if !may_say {
        return Err(unauthorized(
            "while halo places a secrets slot on a node, that node alone says what it deleted",
        ));
    }
    for ValueRef { owner, name, value } in values {
        DELETING.remove(ctx, &(node.clone(), owner, name, value));
    }
    noted(ctx, &node)?;
    let is_done = !HOLDERS.has(ctx, &node);
    match slot.filter(|_| is_done) {
        Some(slot) => ends_there(ctx, slot),
        None => Ok(()),
    }
}

/// Gives up the slot of a node that has nothing left to move or delete. A halo that lets no program
/// do so refuses, which comes back to `reply`: the node's word stands, and so does the slot.
fn ends_there(ctx: &ExecCtx, slot: Slot) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let unplace = halo_contract::Op::Unplace { id: slot.id };
    ctx.emit(halo, &unplace, Reply::Wanted);
    Ok(())
}

pub(crate) fn waiting_for(
    ctx: &QueryCtx,
    node: Key,
    page: &PageRequest,
) -> Result<PageResponse<WaitingValue>, Error> {
    STORED_FOR
        .range_of(ctx, &node, page)?
        .try_map(|(_, owner, name)| {
            let name = (owner, name);
            let (kept, value) = waiting(ctx, &name)?.ok_or_else(|| {
                not_found(format!(
                    "the value of {}/{} left its index behind",
                    name.0, name.1
                ))
            })?;
            Ok(WaitingValue {
                owner,
                name: name.1,
                value,
                sealed: kept.sealed,
            })
        })
}

pub(crate) fn values_of(
    ctx: &QueryCtx,
    node: Key,
    page: &PageRequest,
) -> Result<PageResponse<ValueRef>, Error> {
    HELD_BY
        .range_of(ctx, &node, page)?
        .try_map(|(_, owner, name)| {
            let name = (owner, name);
            let value = HELD_VALUE.get(ctx, &name)?.unwrap_or(UNNUMBERED);
            Ok(ValueRef {
                owner,
                name: name.1,
                value,
            })
        })
}

pub(crate) fn deleting(
    ctx: &QueryCtx,
    node: Key,
    page: &PageRequest,
) -> Result<PageResponse<ValueRef>, Error> {
    Ok(DELETING
        .range_of(ctx, &node, page)?
        .map(|(_, owner, name, value)| ValueRef { owner, name, value }))
}
