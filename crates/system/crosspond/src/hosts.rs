//! Which halos speak for this network on its links: those its holder named that run this program,
//! as halo's placements say at the moment of asking. Neither a name nor a placement alone is enough.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, unexpected_reply};
use halo_contract as halo;

use crate::queries::{holder, page};
use crate::state::{HALOS, NAMED};
use crate::{Holder, Host, Relay};

pub(crate) type Hosts = (Vec<Host>, Option<Vec<u8>>);

type Running = (Vec<Vec<u8>>, Option<Vec<u8>>);

pub(crate) fn named(ctx: &QueryCtx) -> Result<Vec<Relay>, Error> {
    match NAMED.get(ctx)? {
        Some(named) => Ok(named),
        None => Ok(HALOS.get(ctx)?.unwrap_or_default()),
    }
}

pub(crate) fn runs(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let env = ctx.env();
    let ask = halo::Query::SlotOf {
        program: env.program.clone(),
        node: node.to_vec(),
    };
    match ctx.query(env.role(abi::role::HALO)?, &ask)? {
        halo::Reply::SlotOf(slot) => Ok(slot.is_some()),
        other => Err(unexpected_reply(abi::role::HALO, "SlotOf", &other)),
    }
}

fn running(ctx: &QueryCtx, after: Option<Vec<u8>>, limit: u32) -> Result<Running, Error> {
    let env = ctx.env();
    let ask = halo::Query::SlotsOf {
        program: env.program.clone(),
        after,
        limit: Some(limit),
    };
    match ctx.query(env.role(abi::role::HALO)?, &ask)? {
        halo::Reply::SlotsOf {
            placements, next, ..
        } => {
            let nodes = placements.into_iter().map(|slot| slot.node).collect();
            Ok((nodes, next))
        }
        other => Err(unexpected_reply(abi::role::HALO, "SlotsOf", &other)),
    }
}

pub(crate) fn hosts(
    ctx: &QueryCtx,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<Hosts, Error> {
    let limit = page(limit);
    let asked = u32::try_from(limit).unwrap_or(u32::MAX);
    let mut found = BTreeMap::new();
    for relay in named(ctx)? {
        if after.as_ref().is_none_or(|after| relay.key > *after) {
            let runs = runs(ctx, &relay.key)?;
            found.insert(relay.key, (true, runs));
        }
    }
    let (nodes, last) = running(ctx, after, asked)?;
    for node in nodes {
        found.entry(node).or_insert((false, true));
    }
    if let Some(last) = &last {
        found.retain(|key, _| key <= last);
    }
    let cut = found.len() as u64 > limit;
    let hosts: Vec<Host> = found
        .into_iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(|(key, (named, runs))| Host { key, named, runs })
        .collect();
    let next = match cut {
        true => hosts.last().map(|host| host.key.clone()),
        false => last,
    };
    Ok((hosts, next))
}

fn first_running(ctx: &QueryCtx) -> Result<Option<Vec<u8>>, Error> {
    let mut after = None;
    loop {
        let (nodes, next) = running(ctx, after, crate::MAX_PAGE)?;
        if let Some(node) = nodes.into_iter().next() {
            return Ok(Some(node));
        }
        if next.is_none() {
            return Ok(None);
        }
        after = next;
    }
}

pub(crate) fn silent(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    let named = named(ctx)?;
    for relay in &named {
        if runs(ctx, &relay.key)? {
            return Ok(None);
        }
    }
    let by = match holder(ctx)? {
        Holder::Vote => "the validators' vote".to_owned(),
        Holder::Account(account) => format!("account {account} or the validators' vote"),
        Holder::Accounts(accounts) => {
            let accounts: Vec<String> = accounts.iter().map(u64::to_string).collect();
            format!(
                "one of accounts {} or the validators' vote",
                accounts.join(", ")
            )
        }
    };
    let owed = match (first_running(ctx)?, named.first()) {
        (Some(node), _) => format!(
            "{by} names node {}, which runs crosspond already, with crosspond's Halos",
            hex(&node)
        ),
        (None, Some(relay)) => format!(
            "node {}, which Halos names, runs crosspond no more: its owner places it there \
             again with halo's PlaceOn, or, where its slot sits idle, starts its computer with \
             the grant that slot lacks, or {by} names another with crosspond's Halos",
            hex(&relay.key)
        ),
        (None, None) => format!(
            "a node's owner places crosspond on it with halo's PlaceOn, then {by} names it \
             with crosspond's Halos"
        ),
    };
    Ok(Some(format!(
        "no halo speaks for this network, so nothing leaves it over its links: {owed}"
    )))
}

fn hex(key: &[u8]) -> String {
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}
