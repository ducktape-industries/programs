//! Which halos speak for this network on its links: those its holder named that run this program,
//! as halo's placements say at the moment of asking. Neither a name nor a placement alone is enough.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};
use abi::role::halo::Capability;
use halo_role::Given;
use identity_role::{Reference, ask};

use crate::queries::{holder, page};
use crate::state::{HALOS, NAMED};
use crate::{Holder, Host, Relay};

pub(crate) type Hosts = (Vec<Host>, Option<Vec<u8>>);

type Running = (Vec<Vec<u8>>, Option<Vec<u8>>);

/// Why the computers that carry this network's links can't do it or a part of it, as halo says it and a person
/// reads it. Crosspond asks for `abroad` and `upload` as powers it runs without (`REQUIRES`), so a computer
/// whose owner gave neither speaks on, and only what takes one of them fails.
#[derive(Default)]
pub(crate) struct Carriers {
    /// No computer speaks for this network. Nothing else is said then.
    pub(crate) silent: Option<String>,
    /// None that speaks may connect to another network.
    pub(crate) stay_here: Option<String>,
    /// None that speaks may put on this network what another one sends as a file.
    pub(crate) bring_no_files: Option<String>,
}

pub(crate) fn named(ctx: &QueryCtx) -> Result<Vec<Relay>, Error> {
    match NAMED.get(ctx)? {
        Some(named) => Ok(named),
        None => Ok(HALOS.get(ctx)?.unwrap_or_default()),
    }
}

pub(crate) fn runs(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    Ok(halo_role::slot_of(ctx, &ctx.env().program, node)?.is_some())
}

fn running(ctx: &QueryCtx, after: Option<Vec<u8>>, limit: u32) -> Result<Running, Error> {
    let (slots, next) = halo_role::slots_of(ctx, &ctx.env().program, after, limit)?;
    let nodes = slots.into_iter().map(|slot| slot.placement.node);
    Ok((nodes.collect(), next))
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

pub(crate) fn carriers(ctx: &QueryCtx) -> Result<Carriers, Error> {
    let named = named(ctx)?;
    let mut speaking = Vec::new();
    for relay in &named {
        if runs(ctx, &relay.key)? {
            let given = halo_role::given_there(ctx, &relay.key, &ctx.env().program)?;
            speaking.push((&relay.key, given));
        }
    }
    if speaking.is_empty() {
        return Ok(Carriers {
            silent: Some(silent(ctx, &named)?),
            ..Carriers::default()
        });
    }
    let connects = "connect to no computer outside, so no letter leaves here";
    let puts = "put no files here, and updates, pictures and repositories from elsewhere come as \
                files";
    Ok(Carriers {
        silent: None,
        stay_here: unlet(ctx, &speaking, Capability::Abroad, connects)?,
        bring_no_files: unlet(ctx, &speaking, Capability::Upload, puts)?,
    })
}

/// That none of `speaking` may do what `power` opens, as whoever can change it reads it. None where one may,
/// and where halo is from before it tells what each was given.
fn unlet(
    ctx: &QueryCtx,
    speaking: &[(&Vec<u8>, Option<Given>)],
    power: Capability,
    may: &str,
) -> Result<Option<String>, Error> {
    let lacks = |given: &Given| !given.powers.contains(&power);
    let none_may = (speaking.iter()).all(|(_, given)| given.as_ref().is_some_and(lacks));
    if !none_may {
        return Ok(None);
    }
    let nodes: Vec<Vec<u8>> = speaking.iter().map(|(node, _)| node.to_vec()).collect();
    let computers = called(ctx, &nodes)?;
    let whose = match computers.len() {
        1 => "That computer's owner",
        _ => "The owner of one of them",
    };
    Ok(Some(format!(
        "Crosspond on {} may {may}. {whose} can allow it in Computers, and what waits then goes on \
         by itself",
        computers.join(" and on ")
    )))
}

/// These computers as a person knows them: each by its account's name, one that acts no more among them, or
/// by its key where it has no account.
fn called(ctx: &QueryCtx, nodes: &[Vec<u8>]) -> Result<Vec<String>, Error> {
    let are = nodes.iter().cloned().map(Reference::Key).collect();
    let known = ctx.ask_role(ask::Who { are })?;
    let named = nodes.iter().zip(known).map(|(node, known)| {
        let known = known.and_then(|known| known.read());
        known.map_or_else(|| format!("computer {}", hex(node)), |known| known.called())
    });
    Ok(named.collect())
}

fn silent(ctx: &QueryCtx, named: &[Relay]) -> Result<String, Error> {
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
             again with halo's PlaceWithin, or, where its slot sits idle, starts its computer with \
             the grant that slot lacks, or {by} names another with crosspond's Halos",
            hex(&relay.key)
        ),
        (None, None) => format!(
            "a node's owner places crosspond on it with halo's PlaceWithin, then {by} names it \
             with crosspond's Halos"
        ),
    };
    Ok(format!(
        "no halo speaks for this network, so nothing leaves it over its links: {owed}"
    ))
}

fn hex(key: &[u8]) -> String {
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}
