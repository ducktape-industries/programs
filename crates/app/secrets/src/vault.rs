//! Where each secret's value is: the vault slot that holds it, the sealed value a store leaves for
//! the vault, and the ops that move a value in, across a handoff, or out, each moving every open
//! ask of its secret along. Each value has a number, so a late word about one never moves another.
use ::program::{Cause, Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};
use awaits_contract::{Ending, Ends as _, WorkEnd};
use halo_contract::{Query as Halo, Reply as Halos};

use crate::ends::Work;
use crate::following::{PAGE, value_moved};
use crate::rules::stored;
use crate::state::{
    DELETING, HELD, HELD_BY, HELD_VALUE, HOLDERS, Key, NEXT_VALUE, Name, STORED, STORED_FOR,
    STORED_VALUE, UNTAKEN,
};
use crate::{
    NodeValue, Op, PageRequest, PageResponse, SecretRef, Stored, UNNUMBERED, Untaken, ValueRef,
    ValueStanding, WaitingValue,
};

pub const VAULT_LEFT: &str = "the node it was sealed to runs the vault no more";
pub const NODE_LOST: &str = "the node that kept it lost it";

pub(crate) fn vault(ctx: &QueryCtx) -> Result<Option<Key>, Error> {
    let program = ctx.env().program.to_string();
    match ctx.query(halo_contract::PROGRAM, &Halo::OpenSlot { program })? {
        Halos::OpenSlot(slot) => Ok(slot.map(|slot| slot.node)),
        _ => Err(invalid("halo answered OpenSlot with another reply")),
    }
}

pub(crate) fn holder(ctx: &QueryCtx, name: &Name) -> Result<Option<Key>, Error> {
    let Some(node) = HELD.get(ctx, name)? else {
        return Ok(None);
    };
    Ok(placed(ctx, &node)?.then_some(node))
}

fn the_vault(ctx: &QueryCtx) -> Result<Key, Error> {
    vault(ctx)?.ok_or_else(|| {
        not_found(
            "there is no vault: halo has no secrets slot that takes everyone's calls. The validators' vote, or secrets' placers, place one with halo's PlaceOn, or open one that takes only some calls, as a slot its node's owner placed does, with halo's Terms",
        )
    })
}

fn placed(ctx: &QueryCtx, node: &Key) -> Result<bool, Error> {
    let asked = Halo::PlacedSlot {
        program: ctx.env().program.to_string(),
        node: node.clone(),
    };
    match ctx.query(halo_contract::PROGRAM, &asked)? {
        Halos::PlacedSlot(slot) => Ok(slot.is_some()),
        _ => Err(invalid("halo answered PlacedSlot with another reply")),
    }
}

fn value_of(ctx: &QueryCtx, name: &Name) -> Result<u64, Error> {
    Ok(HELD_VALUE.get(ctx, name)?.unwrap_or(UNNUMBERED))
}

fn waiting(ctx: &QueryCtx, name: &Name) -> Result<Option<(Stored, u64)>, Error> {
    let Some(kept) = STORED.get(ctx, name)? else {
        return Ok(None);
    };
    let value = STORED_VALUE.get(ctx, name)?.unwrap_or(UNNUMBERED);
    Ok(Some((kept, value)))
}

fn noted(ctx: &ExecCtx, node: &Key) -> Result<(), Error> {
    let first = PageRequest {
        after: None,
        limit: Some(1),
    };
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

fn unwait(ctx: &ExecCtx, name: &Name) -> Result<Option<(Stored, u64)>, Error> {
    let Some((kept, value)) = waiting(ctx, name)? else {
        return Ok(None);
    };
    STORED.remove(ctx, name);
    STORED_VALUE.remove(ctx, name);
    STORED_FOR.remove(ctx, &(kept.node.clone(), name.0, name.1.clone()));
    noted(ctx, &kept.node)?;
    Ok(Some((kept, value)))
}

fn forgo(ctx: &ExecCtx, name: &Name, why: WorkEnd) -> Result<(), Error> {
    match unwait(ctx, name)? {
        Some((kept, value)) if value != UNNUMBERED => {
            ctx.end(&Work::Value(value), why)?;
            delete(ctx, name, &kept.node, value)
        }
        _ => Ok(()),
    }
}

pub(crate) fn store(ctx: &ExecCtx, name: Name, node: Key, sealed: Vec<u8>) -> Result<(), Error> {
    stored(ctx, &name)?;
    if the_vault(ctx)? != node {
        return Err(invalid(
            "a value is sealed to the vault's node: ask Vault for its key as it is now, and seal the value to that one",
        ));
    }
    let replaced = format!("a newer value of {} took the place of this one", name.1);
    forgo(ctx, &name, WorkEnd::withdrawn(replaced))?;
    let value = NEXT_VALUE.get(ctx)?.unwrap_or(UNNUMBERED + 1);
    NEXT_VALUE.put(ctx, &(value + 1));
    let about = crate::secret_path(name.0, &name.1);
    ctx.ending(Ending::later(&Work::Value(value), about))?;
    STORED_VALUE.put(ctx, &name, &value);
    STORED_FOR.insert(ctx, &(node.clone(), name.0, name.1.clone()));
    HOLDERS.insert(ctx, &node);
    STORED.put(ctx, &name, &Stored { node, sealed });
    UNTAKEN.remove(ctx, &name);
    Ok(())
}

fn holds(ctx: &QueryCtx, name: &Name, node: &Key, value: u64) -> Result<bool, Error> {
    let there = HELD.get(ctx, name)?.as_ref() == Some(node);
    Ok(there && value_of(ctx, name)? == value)
}

fn hold(ctx: &ExecCtx, name: &Name, node: &Key, value: u64) -> Result<(), Error> {
    unhold(ctx, name)?;
    HELD.put(ctx, name, node);
    HELD_VALUE.put(ctx, name, &value);
    HELD_BY.insert(ctx, &(node.clone(), name.0, name.1.clone()));
    DELETING.remove(ctx, &(node.clone(), name.0, name.1.clone(), value));
    UNTAKEN.remove(ctx, name);
    noted(ctx, node)?;
    value_moved(ctx, name, false)
}

fn unhold(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    let Some(node) = HELD.get(ctx, name)? else {
        return Ok(());
    };
    let value = value_of(ctx, name)?;
    HELD.remove(ctx, name);
    HELD_VALUE.remove(ctx, name);
    HELD_BY.remove(ctx, &(node.clone(), name.0, name.1.clone()));
    delete(ctx, name, &node, value)
}

fn taken(ctx: &ExecCtx, node: &Key, name: &Name, value: u64) -> Result<(), Error> {
    let sealed_here =
        waiting(ctx, name)?.is_some_and(|(kept, waits)| (&kept.node, waits) == (node, value));
    if sealed_here {
        unwait(ctx, name)?;
        let held = format!("the vault holds the new value of {}", name.1);
        ctx.end(&Work::Value(value), WorkEnd::done(held))?;
        return hold(ctx, name, node, value);
    }
    match holds(ctx, name, node, value)? {
        true => Ok(()),
        false => delete(ctx, name, node, value),
    }
}

fn handed(ctx: &ExecCtx, node: &Key, from: &Key, name: &Name, value: u64) -> Result<(), Error> {
    let the_vaults = vault(ctx)?.as_ref() == Some(node);
    if the_vaults & holds(ctx, name, from, value)? {
        return hold(ctx, name, node, value);
    }
    match holds(ctx, name, node, value)? {
        true => Ok(()),
        false => delete(ctx, name, node, value),
    }
}

pub(crate) fn held(ctx: &ExecCtx, values: Vec<ValueRef>, from: Option<Key>) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    if !placed(ctx, &node)? {
        return Err(unauthorized(
            "only a node halo places a secrets slot on says it holds a value",
        ));
    }
    for ValueRef { owner, name, value } in values {
        let name = (owner, name);
        match &from {
            Some(from) => handed(ctx, &node, from, &name, value)?,
            None => taken(ctx, &node, &name, value)?,
        }
    }
    Ok(())
}

fn lost(ctx: &ExecCtx, name: &Name, why: &str) -> Result<(), Error> {
    unhold(ctx, name)?;
    let says_of_a_newer_one = UNTAKEN.get(ctx, name)?.is_some();
    let is_the_newest = waiting(ctx, name)?.is_none() & !says_of_a_newer_one;
    if is_the_newest {
        UNTAKEN.put(ctx, name, &why.to_owned());
    }
    value_moved(ctx, name, true)
}

pub(crate) fn dropped(ctx: &ExecCtx, values: Vec<ValueRef>) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    for ValueRef { owner, name, value } in values {
        let name = (owner, name);
        if holds(ctx, &name, &node, value)? {
            lost(ctx, &name, NODE_LOST)?;
        }
    }
    Ok(())
}

pub(crate) fn untaken(ctx: &ExecCtx, values: Vec<Untaken>) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    for Untaken { value, why } in values {
        let name = (value.owner, value.name);
        let sealed_here = waiting(ctx, &name)?
            .is_some_and(|(kept, waits)| (&kept.node, waits) == (&node, value.value));
        if sealed_here {
            unwait(ctx, &name)?;
            let refused = format!("the vault could not take the value of {}: {why}", name.1);
            ctx.end(&Work::Value(value.value), WorkEnd::failed(refused))?;
            UNTAKEN.put(ctx, &name, &why);
        }
    }
    Ok(())
}

pub(crate) fn unplaced(ctx: &ExecCtx, node: Key, secrets: Vec<SecretRef>) -> Result<(), Error> {
    if placed(ctx, &node)? {
        return Err(invalid(
            "halo still places a secrets slot on this node: only its own LostValues says a value is gone",
        ));
    }
    for SecretRef { owner, name } in secrets {
        lost_with(ctx, &node, &(owner, name))?;
    }
    Ok(())
}

fn lost_with(ctx: &ExecCtx, node: &Key, name: &Name) -> Result<(), Error> {
    if HELD.get(ctx, name)?.as_ref() == Some(node) {
        lost(ctx, name, VAULT_LEFT)?;
    }
    let awaited = STORED
        .get(ctx, name)?
        .is_some_and(|kept| &kept.node == node);
    if awaited {
        let left = format!(
            "the vault did not take the value of {}: {VAULT_LEFT}",
            name.1
        );
        forgo(ctx, name, WorkEnd::failed(left))?;
        UNTAKEN.put(ctx, name, &VAULT_LEFT.to_owned());
    }
    Ok(())
}

pub(crate) fn left(ctx: &ExecCtx, node: Key) -> Result<(), Error> {
    if placed(ctx, &node)? {
        return Ok(());
    }
    let page = PageRequest {
        after: None,
        limit: Some(PAGE),
    };
    let held = HELD_BY.range_of(ctx, &node, &page)?.items;
    let awaited = STORED_FOR.range_of(ctx, &node, &page)?.items;
    for (_, owner, name) in held.into_iter().chain(awaited) {
        lost_with(ctx, &node, &(owner, name))?;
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
    let may_say = itself || !placed(ctx, &node)?;
    if !may_say {
        return Err(unauthorized(
            "while halo places a secrets slot on a node, that node alone says what it deleted",
        ));
    }
    for ValueRef { owner, name, value } in values {
        DELETING.remove(ctx, &(node.clone(), owner, name, value));
    }
    noted(ctx, &node)
}

pub(crate) fn unplaced_holders(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Key>, Error> {
    let mut holders = HOLDERS.range(ctx, page)?;
    let mut unplaced = Vec::new();
    for node in std::mem::take(&mut holders.items) {
        if !placed(ctx, &node)? {
            unplaced.push(node);
        }
    }
    holders.items = unplaced;
    Ok(holders)
}

pub(crate) fn release(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    unhold(ctx, name)?;
    let removed = format!("the secret {} was removed", name.1);
    forgo(ctx, name, WorkEnd::withdrawn(removed))?;
    UNTAKEN.remove(ctx, name);
    Ok(())
}

pub(crate) fn held_by(
    ctx: &QueryCtx,
    node: Key,
    page: &PageRequest,
) -> Result<PageResponse<SecretRef>, Error> {
    Ok(HELD_BY
        .range_of(ctx, &node, page)?
        .map(|(_, owner, name)| SecretRef { owner, name }))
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
            let value = value_of(ctx, &name)?;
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

pub(crate) fn value(ctx: &QueryCtx, name: &Name) -> Result<ValueStanding, Error> {
    let held = match holder(ctx, name)? {
        Some(node) => Some(NodeValue {
            node,
            value: value_of(ctx, name)?,
        }),
        None => None,
    };
    let waiting = waiting(ctx, name)?.map(|(kept, value)| NodeValue {
        node: kept.node,
        value,
    });
    let left = held.is_none() & waiting.is_none() & HELD.get(ctx, name)?.is_some();
    let untaken = UNTAKEN.get(ctx, name)?;
    Ok(ValueStanding {
        held,
        waiting,
        untaken: untaken.or_else(|| left.then(|| VAULT_LEFT.to_owned())),
    })
}
