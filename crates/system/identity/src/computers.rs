//! Which program accounts are computers' of this network: each one the halo role manages for a node,
//! and any other whose every key is a computer's own and which no program runs, whoever made it.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use abi::role;

use crate::rules::{ACCOUNTS, MANAGED, halo_account, save};
use crate::{Account, Category, Control, Key, Life};

/// Says of `account` whether it is a computer's. One with no key and no script stays what it was.
pub(crate) fn settle(ctx: &QueryCtx, account: &mut Account) -> Result<(), Error> {
    let Control::Program {
        manager,
        category: category @ (Category::Agent | Category::Computer),
        life,
        script,
    } = &mut account.control
    else {
        return Ok(());
    };
    let is_halos = halo_account(ctx)? == Some(*manager);
    let keys = match life {
        Life::Active { keys } | Life::Suspended { keys } => keys.as_slice(),
        Life::Revoked => &[],
    };
    *category = match (is_halos, script, keys) {
        (true, ..) => Category::Computer,
        (false, Some(_), _) => Category::Agent,
        (false, None, []) => return Ok(()),
        (false, None, keys) => match every_one_is_a_computers(ctx, keys)? {
            true => Category::Computer,
            false => Category::Agent,
        },
    };
    Ok(())
}

pub(crate) fn settled(ctx: &ExecCtx, account: Account) -> Result<(), Error> {
    let mut now = account.clone();
    settle(ctx, &mut now)?;
    match now == account {
        true => Ok(()),
        false => save(ctx, now),
    }
}

pub(crate) fn settled_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = MANAGED.batch(ctx, after.as_deref(), limit)?;
    for ((_, number), ()) in batch.rows {
        if let Some(account) = ACCOUNTS.get(ctx, &number)? {
            settled(ctx, account)?;
        }
    }
    Ok(batch.next)
}

fn every_one_is_a_computers(ctx: &QueryCtx, keys: &[Key]) -> Result<bool, Error> {
    for held in keys {
        let is_a_computers = is_a_members(ctx, &held.key)? || is_a_nodes(ctx, &held.key)?;
        if !is_a_computers {
            return Ok(false);
        }
    }
    Ok(true)
}

fn is_a_members(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    let env = ctx.env();
    let Some(validators) = env.roles.get(role::VALIDATORS) else {
        return Ok(false);
    };
    let asked = valset_contract::Query::Membership { key: key.to_vec() };
    match ctx.query(validators, &asked)? {
        valset_contract::Reply::Membership(membership) => Ok(membership.is_some()),
        other => Err(unexpected_reply(validators, "Membership", &other)),
    }
}

fn is_a_nodes(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    let env = ctx.env();
    let Some(halo) = env.roles.get(role::HALO) else {
        return Ok(false);
    };
    let asked = halo_contract::Query::Node { key: key.to_vec() };
    match ctx.query(halo, &asked)? {
        halo_contract::Reply::Node(node) => Ok(node.is_some()),
        other => Err(unexpected_reply(halo, "Node", &other)),
    }
}
