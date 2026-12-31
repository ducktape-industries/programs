//! What another network gets here beside the room it shares with this one: whether its people write
//! to the people and agents here directly, kept by the network's id and off until whoever holds this
//! network's links says so. crosspond announces what this network lets another use, by which the
//! shared room opens by itself for one it lets use messages by name, and all kept for a network goes
//! as messages are shut to it.
use ::program::{Error, ExecCtx, NetworkId, QueryCtx};
use crosspond_contract::lets::{LET_KIND, Let, NETWORK, by_whoever_holds_links, let_use};
use crosspond_trait::{CLOSED_KIND, Known, LINK, LINKED_KIND, LinkId, OpenedBy};
use messaging_protocol::Op as Wire;
use protocol::Protocol as _;
use store::Set;
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place};

use crate::ChannelRow;
use crate::state::{CHANNELS, ChannelId, room};

pub(crate) const WRITE_DIRECTLY: Set<NetworkId> = Set::new("writes-directly/");

/// The shared rooms whose link closed, until their rows are written again: a room's row takes its
/// owner's writes alone.
pub(crate) const LEFT: Set<ChannelId> = Set::new("link-closed/");

pub(crate) fn hear_of_networks(ctx: &ExecCtx) -> Result<(), Error> {
    if subscriptions_trait::seated(ctx).is_none() {
        return Ok(());
    }
    for below in [LINK, NETWORK] {
        let at = Place::at_role::<crosspond_trait::Op>(vec![below.to_owned()]);
        subscriptions_trait::subscribe(ctx, at, Hears::All)?;
    }
    Ok(())
}

pub(crate) fn let_direct(ctx: &ExecCtx, network: NetworkId, may: bool) -> Result<(), Error> {
    let holder = crosspond_trait::here(ctx)?.holder;
    let does = "says whether another network's people write to people here directly";
    by_whoever_holds_links(ctx, &holder, crate::ROLE, does)?;
    match may {
        true => WRITE_DIRECTLY.insert(ctx, &network),
        false => WRITE_DIRECTLY.remove(ctx, &network),
    }
    Ok(())
}

pub(crate) fn writes_directly(ctx: &QueryCtx, network: NetworkId) -> bool {
    WRITE_DIRECTLY.has(ctx, &network)
}

pub(crate) fn announced(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let keeper = crosspond_trait::seated(ctx);
    if keeper.is_none() || keeper != activity.program() {
        return Ok(());
    }
    match activity.kind.as_str() {
        LET_KIND => what_is_let_changed(ctx, let_use(&activity.event)?),
        LINKED_KIND => {
            let Known { link, .. } = crosspond_trait::known(&activity.event)?;
            share_a_room(ctx, link)
        }
        CLOSED_KIND => leave_its_room(ctx, crosspond_trait::closed(&activity.event)?),
        _ => Ok(()),
    }
}

/// Nothing written in the room reaches the other network once the link is closed, and a later link has a
/// room of its own.
fn leave_its_room(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    let id = crate::pond_channel_id(link);
    let Some(was) = room(ctx, &id)?.filter(|room| !room.archived) else {
        return Ok(());
    };
    LEFT.insert(ctx, &id);
    let now = ChannelRow {
        archived: true,
        ..was.clone()
    };
    crate::opened::lists(ctx, Some(&was), &now);
    crate::discussed::retell(ctx, &id);
    crate::workspace::tell_again(ctx, &id)
}

fn what_is_let_changed(ctx: &ExecCtx, change: Let) -> Result<(), Error> {
    let Let { network, role, by } = change;
    if role != Wire::ROLE {
        return Ok(());
    }
    match by {
        None => {
            WRITE_DIRECTLY.remove(ctx, &network);
            Ok(())
        }
        Some(OpenedBy::Name) => {
            for link in crosspond_trait::links_to(ctx, network)? {
                share_a_room(ctx, link)?;
            }
            Ok(())
        }
        Some(_) => Ok(()),
    }
}

/// A network the door let in gets its room with its first message, so that whoever may connect fills
/// nobody's list with rooms where nothing is said.
fn share_a_room(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    let row = crosspond_trait::link(ctx, link)?;
    let stands = row.is_some_and(|row| !row.closed && row.peer.is_some());
    let has_one = CHANNELS.has(ctx, &crate::pond_channel_id(link));
    if has_one || !stands {
        return Ok(());
    }
    match crosspond_trait::opened_by(ctx, link, Wire::ROLE)? {
        Some(OpenedBy::Name) => crate::linked::open_pond(ctx, link),
        _ => Ok(()),
    }
}
