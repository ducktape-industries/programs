//! What this network decided about another by that network's id, which stands before a link to it is
//! open: the roles it takes from it, and that it parts from it. `Take` writes the decision down and
//! carries it out over each link whose other end is known, and `carriage::paired` does so for each one
//! made later, so nobody has to wait for a link and name its number. While it stands, no port shuts the
//! role on that network's links: the next one would open it again.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, invalid, wrong_state};

use super::{carriage, closing, link, open_links, put_port, reaching, steward, take_too, welcome};
use crate::queries::takes;
use crate::state::{DOOR, HEARING, JOINED, LINKS, PORTS, TAKES};
use crate::{Decision, Door, LinkId, NetworkId, OpenedBy};

pub(crate) fn decide(ctx: &ExecCtx, network: NetworkId, decision: Decision) -> Result<(), Error> {
    steward(ctx)?;
    match decision {
        Decision::Take { role, welcome } => take(ctx, network, role, welcome),
        Decision::StopTaking { role } => stop_taking(ctx, network, role),
        Decision::Part => part(ctx, network),
    }
}

fn take(
    ctx: &ExecCtx,
    network: NetworkId,
    role: String,
    welcome: Option<Vec<u8>>,
) -> Result<(), Error> {
    TAKES.put(ctx, &(network, role.clone()), &welcome);
    for id in open_links(ctx, network)? {
        if link(ctx, id)?.peer.is_some() {
            takes_over(ctx, id, &role, welcome.as_deref())?;
        }
    }
    Ok(())
}

/// Takes `role` from every network that has one of the roles `like`, each as it has that one: over the
/// links named for it, over those the door let in, by the decisions that wait for a link, and by the door
/// from now on.
pub(crate) fn open_like(ctx: &ExecCtx, role: String, like: Vec<String>) -> Result<(), Error> {
    steward(ctx)?;
    if like.is_empty() {
        return Err(invalid(
            "like names no role: give one or more whose networks are to use the new one",
        ));
    }
    let mut named = BTreeSet::new();
    let mut let_in = BTreeSet::new();
    for one in &like {
        for id in every_link_that_has(ctx, one)? {
            match carriage::opened_by(ctx, id, one)? {
                Some(OpenedBy::Door) => let_in.insert(id),
                _ => named.insert(id),
            };
        }
    }
    for id in named {
        takes_over(ctx, id, &role, None)?;
    }
    for id in let_in {
        if !carriage::open_to(ctx, id, &role)? {
            let mut joined = JOINED.get(ctx, &id)?.unwrap_or_default();
            joined.push(role.clone());
            JOINED.put(ctx, &id, &joined);
            carriage::joined(ctx, id, std::slice::from_ref(&role));
        }
    }
    for ((network, taken), _) in TAKES.all(ctx)? {
        let key = (network, role.clone());
        if like.contains(&taken) & !TAKES.has(ctx, &key) {
            TAKES.put(ctx, &key, &None);
        }
    }
    let gives_one = |door: &Door| door.roles.iter().any(|role| like.contains(role));
    if let Some(door) = DOOR.get(ctx)?.flatten().filter(gives_one) {
        let Door { mut roles, welcome } = door;
        roles.push(role);
        super::door(ctx, Some(Door { roles, welcome }))?;
    }
    Ok(())
}

fn every_link_that_has(ctx: &ExecCtx, role: &str) -> Result<Vec<LinkId>, Error> {
    let (mut links, mut after) = (Vec::new(), None);
    loop {
        let (page, next) = takes(ctx, role, after, None)?;
        links.extend(page);
        if next.is_none() {
            return Ok(links);
        }
        after = next;
    }
}

/// Every decision to take a role from the network of a link whose other end has just come to be known.
pub(super) fn carried_out(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let network = link(ctx, id)?.network;
    for ((_, role), welcome) in TAKES.scan(ctx, TAKES.prefix_of(&network))? {
        takes_over(ctx, id, &role, welcome.as_deref())?;
    }
    Ok(())
}

pub(super) fn keeps_what_is_taken(
    ctx: &ExecCtx,
    role: &str,
    before: &[LinkId],
    after: &[LinkId],
) -> Result<(), Error> {
    for id in before.iter().filter(|id| !after.contains(id)) {
        let Some(row) = LINKS.get(ctx, id)? else {
            continue;
        };
        let is_taken = TAKES.has(ctx, &(row.network, role.to_owned()));
        if is_taken & !row.closed {
            return Err(wrong_state(format!(
                "it is decided that {role} is taken from {}, over link {id} and any later one, so a port does not shut it: send Decide with StopTaking for that network",
                row.name
            )));
        }
    }
    Ok(())
}

/// What the door let a link in for is less than what the role gives a network named for it, so only a
/// link named already is passed over. One the door let in was welcomed then.
fn takes_over(ctx: &ExecCtx, id: LinkId, role: &str, op: Option<&[u8]>) -> Result<(), Error> {
    let opened = carriage::opened_by(ctx, id, role)?;
    if opened == Some(OpenedBy::Name) {
        return Ok(());
    }
    take_too(ctx, id, role)?;
    if let Some(op) = op.filter(|_| opened.is_none()) {
        welcome(ctx, id, role, op);
    }
    Ok(())
}

fn stop_taking(ctx: &ExecCtx, network: NetworkId, role: String) -> Result<(), Error> {
    if let Some(open) = carriage::to_every_link(ctx, &role)? {
        return Err(wrong_state(format!(
            "{} takes {role} from every linked network by its own code, so nothing shuts one of them out of it but closing the link to it: decide to part",
            open.program
        )));
    }
    TAKES.remove(ctx, &(network, role.clone()));
    for id in open_links(ctx, network)? {
        let mut joined = JOINED.get(ctx, &id)?.unwrap_or_default();
        joined.retain(|joined| *joined != role);
        match joined.is_empty() {
            true => JOINED.remove(ctx, &id),
            false => JOINED.put(ctx, &id, &joined),
        }
        let mut from = PORTS.get(ctx, &role)?.unwrap_or_default();
        from.retain(|from| *from != id);
        put_port(ctx, &role, &from);
        HEARING.remove(ctx, &(id, role.clone()));
    }
    Ok(())
}

fn part(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    for (key, _) in TAKES.scan(ctx, TAKES.prefix_of(&network))? {
        TAKES.remove(ctx, &key);
    }
    reaching::give_up(
        ctx,
        network,
        "this network parted from it before a link was open",
    )?;
    for id in open_links(ctx, network)? {
        closing::shut(ctx, id, link(ctx, id)?)?;
    }
    Ok(())
}
