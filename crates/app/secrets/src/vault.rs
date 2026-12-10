//! Where each secret's value is: the vault slot that holds it, the sealed value a store leaves for
//! the vault, and the ops that move a value in, across a handoff, or out, each moving every open
//! ask of its secret along.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};
use halo_contract::{Placement, Query as Halo, Reply as Halos};

use crate::asks::{admits, ask_row, put_ask};
use crate::rules::stored;
use crate::state::{ASKS_OF_SECRET, HELD, HELD_BY, HOLDERS, INJECT, Key, Name, STORED, STORED_FOR};
use crate::{AskRow, AskState, For, PageRequest, PageResponse, SecretRef, Stored, StoredRow};

pub(crate) fn slot_of(
    ctx: &QueryCtx,
    program: String,
    node: Key,
) -> Result<Option<Placement>, Error> {
    match ctx.query(halo_contract::PROGRAM, &Halo::SlotOf { program, node })? {
        Halos::SlotOf(slot) => Ok(slot),
        _ => Err(invalid("halo answered SlotOf with another reply")),
    }
}

pub(crate) fn vault(ctx: &QueryCtx) -> Result<Option<Key>, Error> {
    let program = ctx.env().program.to_string();
    let mut newest: Option<Placement> = None;
    let mut after = None;
    loop {
        let asked = Halo::SlotsOf {
            program: program.clone(),
            after,
            limit: None,
        };
        let Halos::SlotsOf {
            placements, next, ..
        } = ctx.query(halo_contract::PROGRAM, &asked)?
        else {
            return Err(invalid("halo answered SlotsOf with another reply"));
        };
        for slot in placements {
            if newest.as_ref().is_none_or(|kept| slot.id > kept.id) {
                newest = Some(slot);
            }
        }
        match next {
            Some(node) => after = Some(node),
            None => return Ok(newest.map(|slot| slot.node)),
        }
    }
}

pub(crate) fn holder(ctx: &QueryCtx, name: &Name) -> Result<Option<Key>, Error> {
    let Some(node) = HELD.get(ctx, name)? else {
        return Ok(None);
    };
    let program = ctx.env().program.to_string();
    Ok(slot_of(ctx, program, node.clone())?.map(|_| node))
}

fn the_vault(ctx: &QueryCtx) -> Result<Key, Error> {
    vault(ctx)?.ok_or_else(|| not_found("no node runs a secrets slot, so there is no vault"))
}

pub(crate) fn store(ctx: &ExecCtx, name: Name, node: Key, sealed: Vec<u8>) -> Result<(), Error> {
    stored(ctx, &name)?;
    if the_vault(ctx)? != node {
        return Err(invalid(
            "a value is sealed to the vault's node: the one the Vault query answers",
        ));
    }
    if let Some(old) = STORED.get(ctx, &name)? {
        STORED_FOR.remove(ctx, &(old.node, name.0, name.1.clone()));
    }
    STORED_FOR.insert(ctx, &(node.clone(), name.0, name.1.clone()));
    STORED.put(ctx, &name, &Stored { node, sealed });
    Ok(())
}

fn hold(ctx: &ExecCtx, name: &Name, node: &Key) -> Result<(), Error> {
    if let Some(old) = HELD.get(ctx, name)? {
        unhold(ctx, name, &old)?;
    }
    HELD.put(ctx, name, node);
    HELD_BY.insert(ctx, &(node.clone(), name.0, name.1.clone()));
    HOLDERS.insert(ctx, node);
    Ok(())
}

fn unhold(ctx: &ExecCtx, name: &Name, node: &Key) -> Result<(), Error> {
    HELD.remove(ctx, name);
    HELD_BY.remove(ctx, &(node.clone(), name.0, name.1.clone()));
    let first = PageRequest {
        after: None,
        limit: Some(1),
    };
    if HELD_BY.range_of(ctx, node, &first)?.items.is_empty() {
        HOLDERS.remove(ctx, node);
    }
    Ok(())
}

fn moved(ctx: &QueryCtx, name: &Name, row: &AskRow, held: bool) -> Result<Option<AskState>, Error> {
    let state = match (&row.state, held) {
        (AskState::Answered { .. } | AskState::Declined, _) => return Ok(None),
        (_, false) => AskState::WaitingValue,
        (AskState::WaitingValue, true) => {
            let policy = stored(ctx, name)?.access.inject;
            match row.why {
                For::Inject { account, .. } if admits(ctx, policy, name.0, account)? => {
                    AskState::Admitted
                }
                For::Inject { .. } | For::Deliver => AskState::WaitingOwner,
            }
        }
        (state, true) => state.clone(),
    };
    Ok(Some(state))
}

fn follow_value(ctx: &ExecCtx, name: &Name, held: bool) -> Result<(), Error> {
    for (_, _, id) in ASKS_OF_SECRET.scan(ctx, ASKS_OF_SECRET.prefix_of(name))? {
        let Some(mut row) = ask_row(ctx, id)? else {
            continue;
        };
        let Some(state) = moved(ctx, name, &row, held)? else {
            continue;
        };
        row.state = state;
        put_ask(ctx, id, &row)?;
    }
    Ok(())
}

pub(crate) fn held(ctx: &ExecCtx, secrets: Vec<SecretRef>, from: Option<Key>) -> Result<(), Error> {
    let signer = ctx.env().signer()?;
    if the_vault(ctx)? != signer {
        return Err(unauthorized("only the vault's node says it holds a value"));
    }
    for SecretRef { owner, name } in secrets {
        let name = (owner, name);
        match &from {
            None => {
                let kept = STORED.get(ctx, &name)?.ok_or_else(|| {
                    not_found(format!(
                        "no value of {}/{} waits for the vault",
                        name.0, name.1
                    ))
                })?;
                if kept.node != signer {
                    return Err(invalid(format!(
                        "the value of {}/{} was sealed to another node",
                        name.0, name.1
                    )));
                }
                STORED.remove(ctx, &name);
                STORED_FOR.remove(ctx, &(signer.clone(), name.0, name.1.clone()));
                hold(ctx, &name, &signer)?;
            }
            Some(from) => {
                if HELD.get(ctx, &name)?.as_ref() != Some(from) {
                    return Err(invalid(format!(
                        "{}/{} is not held by the node it is handed from",
                        name.0, name.1
                    )));
                }
                hold(ctx, &name, &signer)?;
            }
        }
        follow_value(ctx, &name, true)?;
    }
    Ok(())
}

pub(crate) fn dropped(ctx: &ExecCtx, secrets: Vec<SecretRef>) -> Result<(), Error> {
    let signer = ctx.env().signer()?;
    for SecretRef { owner, name } in secrets {
        let name = (owner, name);
        if HELD.get(ctx, &name)?.as_ref() != Some(&signer) {
            return Err(unauthorized(format!(
                "only the node holding {}/{} says it lost its value",
                name.0, name.1
            )));
        }
        unhold(ctx, &name, &signer)?;
        follow_value(ctx, &name, false)?;
    }
    Ok(())
}

pub(crate) fn unplaced(ctx: &ExecCtx, node: Key, secrets: Vec<SecretRef>) -> Result<(), Error> {
    let program = ctx.env().program.to_string();
    if slot_of(ctx, program, node.clone())?.is_some() {
        return Err(invalid(
            "halo still places a secrets slot on this node: only its own Dropped says a value is gone",
        ));
    }
    for SecretRef { owner, name } in secrets {
        let name = (owner, name);
        if HELD.get(ctx, &name)?.as_ref() != Some(&node) {
            continue;
        }
        unhold(ctx, &name, &node)?;
        follow_value(ctx, &name, false)?;
    }
    Ok(())
}

pub(crate) fn unplaced_holders(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Key>, Error> {
    let program = ctx.env().program.to_string();
    let mut holders = HOLDERS.range(ctx, page)?;
    let mut unplaced = Vec::new();
    for node in std::mem::take(&mut holders.items) {
        if slot_of(ctx, program.clone(), node.clone())?.is_none() {
            unplaced.push(node);
        }
    }
    holders.items = unplaced;
    Ok(holders)
}

pub(crate) fn release(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    if let Some(node) = HELD.get(ctx, name)? {
        unhold(ctx, name, &node)?;
    }
    if let Some(kept) = STORED.get(ctx, name)? {
        STORED_FOR.remove(ctx, &(kept.node, name.0, name.1.clone()));
    }
    STORED.remove(ctx, name);
    INJECT.remove(ctx, name);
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

pub(crate) fn stored_for(
    ctx: &QueryCtx,
    node: Key,
    page: &PageRequest,
) -> Result<PageResponse<StoredRow>, Error> {
    STORED_FOR
        .range_of(ctx, &node, page)?
        .try_map(|(_, owner, name)| {
            let kept = STORED.get(ctx, &(owner, name.clone()))?.ok_or_else(|| {
                not_found(format!("the value of {owner}/{name} left its index behind"))
            })?;
            Ok(StoredRow {
                owner,
                name,
                sealed: kept.sealed,
            })
        })
}
