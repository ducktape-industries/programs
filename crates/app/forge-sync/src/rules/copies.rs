//! A copy: a mirror of the head branch alone of another network's repository, which begins with what the
//! branch stands at and holds nothing of what came before. It is asked for by that network and not by a
//! link to it, so that one vote links the two and begins it: over a link that is open at once, else over
//! the next one that is. As forge-sync is shut to that network a copy that still waits goes: else a link
//! opened later for something else would begin it. One that has begun stands still until its role opens.
use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use awaits_role::{Ending, Ends as _};
use crosspond_contract::ask::RoleFrom;
use crosspond_trait::{Known, LinkId};
use forge_sync_protocol::PAGE;
use subscriptions_trait::{Hears, Place, subscribe};

use super::{PORT, link_is_open, mirror, network_of, sharing};
use crate::state::{COPIES, Copy, MIRRORS};
use crate::{Copied, Copying, Mirror, NetworkId, Syncing};

pub(crate) fn copy(
    ctx: &ExecCtx,
    network: NetworkId,
    repo: String,
    local: String,
) -> Result<(), Error> {
    programs_role::by_the_vote_or_the_names_holder(ctx, "copies another workspace's code")?;
    let key = (network, repo.clone());
    let local = match COPIES.get(ctx, &key)? {
        Some(held) => held.local,
        None => {
            mirror::name_is_free(ctx, &local)?;
            is_wanted_by_no_other(ctx, &local)?;
            local
        }
    };
    hears_of_links(ctx)?;
    sharing::hears_its_role(ctx, &network)?;
    let link = known_link_to(ctx, network)?;
    let copy = Copy {
        local: local.clone(),
        waits: link.is_none(),
    };
    COPIES.put(ctx, &key, &copy);
    match link {
        Some(link) => mirror::go_on_over(ctx, local, link, repo),
        None => ctx.ending(Ending::Now),
    }
}

fn is_wanted_by_no_other(ctx: &QueryCtx, local: &str) -> Result<(), Error> {
    let mut held = COPIES.scan(ctx, COPIES.prefix_of(&()))?.into_iter();
    match held.any(|(_, copy)| copy.local == local) {
        true => Err(wrong_state(format!(
            "another copy waits for a link to be {local} here: this one takes a name of its own"
        ))),
        false => Ok(()),
    }
}

fn hears_of_links(ctx: &ExecCtx) -> Result<(), Error> {
    let at = Place::at_role::<crosspond_trait::Op>(vec![crosspond_trait::LINK.to_owned()]);
    subscribe(ctx, at, Hears::All).map(drop)
}

/// One that packets go over.
fn known_link_to(ctx: &QueryCtx, network: NetworkId) -> Result<Option<LinkId>, Error> {
    for link in crosspond_trait::links_to(ctx, network)? {
        let row = crosspond_trait::link(ctx, link)?;
        if row.is_some_and(|row| !row.closed && row.peer.is_some()) {
            return Ok(Some(link));
        }
    }
    Ok(None)
}

/// Begins each copy of a network's that waited for a link to it.
pub(crate) fn linked(ctx: &ExecCtx, Known { link, network }: Known) -> Result<(), Error> {
    let of_it = COPIES.prefix_of(&network).limit(u64::from(PAGE));
    for (key, copy) in COPIES.scan(ctx, of_it)? {
        if !copy.waits {
            continue;
        }
        let local = copy.local.clone();
        let begun = Copy {
            waits: false,
            ..copy
        };
        COPIES.put(ctx, &key, &begun);
        mirror::go_on_over(ctx, local, link, key.1)?;
    }
    Ok(())
}

/// The role shut to the network, which is heard a block later: what waits goes on waiting where it opened
/// again meanwhile. One that had begun over an older link keeps what it holds.
pub(crate) fn shut(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    let of_it = COPIES.prefix_of(&network).limit(u64::from(PAGE));
    let mut waiting = COPIES.scan(ctx, of_it)?;
    waiting.retain(|(_, copy)| copy.waits);
    if waiting.is_empty() {
        return Ok(());
    }
    let role = PORT.to_owned();
    let stands = ctx.ask_role(RoleFrom { network, role })?;
    if stands.decided || stands.open.is_some() {
        return sharing::hears_its_role(ctx, &network);
    }
    for (key, copy) in waiting {
        match MIRRORS.has(ctx, &copy.local) {
            true => COPIES.put(
                ctx,
                &key,
                &Copy {
                    waits: false,
                    ..copy
                },
            ),
            false => COPIES.remove(ctx, &key),
        }
    }
    Ok(())
}

pub(crate) fn end_copy(ctx: &ExecCtx, network: NetworkId, repo: String) -> Result<(), Error> {
    programs_role::by_the_vote_or_the_names_holder(ctx, "ends a copy of another workspace's code")?;
    let key = (network, repo);
    let Some(copy) = COPIES.get(ctx, &key)? else {
        return Ok(());
    };
    COPIES.remove(ctx, &key);
    match MIRRORS.has(ctx, &copy.local) {
        true => mirror::end(ctx, copy.local),
        false => Ok(()),
    }
}

fn copied_by(ctx: &QueryCtx, row: &Mirror) -> Result<Option<(NetworkId, String)>, Error> {
    let key = (network_of(ctx, row.link)?, row.repo.clone());
    let copy = COPIES.get(ctx, &key)?;
    Ok(copy.filter(|copy| copy.local == row.local).map(|_| key))
}

/// Whether a mirror is a copy, and so of one branch.
pub(super) fn holds(ctx: &QueryCtx, row: &Mirror) -> Result<bool, Error> {
    Ok(copied_by(ctx, row)?.is_some())
}

/// The mirror that held a copy was ended by itself.
pub(super) fn forgets(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    if let Some(key) = copied_by(ctx, row)? {
        COPIES.remove(ctx, &key);
    }
    Ok(())
}

pub(crate) fn copied(
    ctx: &QueryCtx,
    network: NetworkId,
    repo: String,
) -> Result<Option<Copied>, Error> {
    let Some(Copy { local, waits }) = COPIES.get(ctx, &(network, repo))? else {
        return Ok(None);
    };
    let row = MIRRORS.get(ctx, &local)?;
    let has_synced = row.as_ref().is_some_and(|row| row.synced.is_some());
    let page = match has_synced {
        true => mirror::mirror_link(ctx, &local)?,
        false => None,
    };
    let stands = match row.filter(|_| !waits) {
        None => Copying::Connecting,
        Some(row) if !link_is_open(ctx, row.link)? => Copying::LinkClosed,
        Some(row) if crosspond_trait::opened_by(ctx, row.link, PORT)?.is_none() => Copying::Shut,
        Some(row) => match row.state {
            Syncing::Idle => Copying::InStep,
            Syncing::Failed { why } => Copying::Failed { why },
            _ => Copying::Syncing,
        },
    };
    Ok(Some(Copied {
        local,
        page,
        stands,
    }))
}
