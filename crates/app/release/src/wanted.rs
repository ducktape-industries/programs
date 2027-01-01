//! A channel followed by the network that publishes it, not by a link to it: at once over a link that
//! carries packets, else kept as a wish, carried out as such a link is announced and gone once release is
//! shut to that network. Dropped, it is followed over none of that network's links any more.
use ::program::{Error, ExecCtx, QueryCtx};
use awaits_role::{Ending, Ends as _, Unhindered};
use crosspond_contract::ask::RoleFrom;
use crosspond_contract::lets::Let;
use crosspond_trait::Known;

use crate::rules::{self, Subscribing};
use crate::state::{FOLLOWS, WANTED, WANTED_AUTO};
use crate::{
    Follow, Followed, Following, LinkId, NetworkId, PageRequest, PageResponse, ROLE, Wanted,
};

pub(crate) fn follow(ctx: &ExecCtx, wanted: Wanted) -> Result<(), Error> {
    if let Some(link) = rules::link_to_follow_over(ctx, wanted.network, &wanted.channel)? {
        return rules::follow(ctx, over(link, wanted));
    }
    let key = (wanted.network, wanted.channel.clone());
    let is_auto_already = WANTED_AUTO.has(ctx, &key);
    rules::may_follow(
        ctx,
        &wanted.channel,
        wanted.ring,
        wanted.auto && !is_auto_already,
    )?;
    rules::hear_of_networks(ctx)?;
    let wanted = Wanted {
        auto: wanted.auto || is_auto_already,
        ..wanted
    };
    WANTED.put(ctx, &key, &wanted);
    rules::keep_automatic(ctx, &WANTED_AUTO, &key, wanted.auto)?;
    Unhindered(ctx).ending(Ending::Now)
}

pub(crate) fn unfollow(ctx: &ExecCtx, key: &(NetworkId, String)) -> Result<(), Error> {
    rules::release_holder(ctx, "stops following a channel")?;
    forget(ctx, key)?;
    for link in crosspond_trait::links_to(ctx, key.0)? {
        rules::unfollow(ctx, link, key.1.clone())?;
    }
    Ok(())
}

/// Follows each channel wanted of a network, as its link's other end is known.
pub(crate) fn linked(ctx: &ExecCtx, Known { link, network }: Known) -> Result<(), Error> {
    for (key, wanted) in WANTED.scan(ctx, WANTED.prefix_of(&network).limit(rules::PAGE))? {
        rules::begin_to_follow(ctx, over(link, wanted))?;
        forget(ctx, &key)?;
    }
    Ok(())
}

/// As release is shut to a network, what was wanted of it goes: else a link that opens later for something
/// else, such as a channel both share, would begin it again. This is heard a block after, and what was
/// wanted stands where release opened to that network again meanwhile.
pub(crate) fn what_is_let_changed(ctx: &ExecCtx, change: Let) -> Result<(), Error> {
    let Let { network, role, by } = change;
    if role != ROLE || by.is_some() {
        return Ok(());
    }
    let stands = ctx.ask_role(RoleFrom { network, role })?;
    if stands.decided || stands.open.is_some() {
        return Ok(());
    }
    for (key, _) in WANTED.scan(ctx, WANTED.prefix_of(&network).limit(rules::PAGE))? {
        forget(ctx, &key)?;
    }
    Ok(())
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Wanted>, Error> {
    let page = WANTED.range(ctx, &page.bounded(rules::PAGE))?;
    Ok(page.map(|(_, wanted)| wanted))
}

pub(crate) fn followed(
    ctx: &QueryCtx,
    network: NetworkId,
    channel: String,
) -> Result<Option<Followed>, Error> {
    let (mut over_a_closed_link, mut is_linked) = (None, false);
    for link in crosspond_trait::links_to(ctx, network)? {
        let Some(follow) = FOLLOWS.get(ctx, &(link, channel.clone()))? else {
            is_linked |= crosspond_trait::is_open(ctx, link)?;
            continue;
        };
        let Follow {
            auto, ring, state, ..
        } = rules::standing(ctx, follow)?;
        let is_over_a_closed_link = state == Following::LinkClosed;
        let followed = Followed {
            auto,
            ring,
            state: Some(state),
        };
        if !is_over_a_closed_link {
            let comes_in = crosspond_trait::opened_by(ctx, link, ROLE)?.is_some();
            return Ok(comes_in.then_some(followed));
        }
        over_a_closed_link = Some(followed);
    }
    let wanted = WANTED.get(ctx, &(network, channel))?;
    let waits = wanted.map(|Wanted { auto, ring, .. }| Followed {
        auto,
        ring,
        state: None,
    });
    Ok(waits.or(over_a_closed_link.filter(|_| !is_linked)))
}

fn forget(ctx: &ExecCtx, key: &(NetworkId, String)) -> Result<(), Error> {
    WANTED.remove(ctx, key);
    rules::keep_automatic(ctx, &WANTED_AUTO, key, false)
}

fn over(link: LinkId, wanted: Wanted) -> Subscribing {
    Subscribing {
        link,
        channel: wanted.channel,
        auto: wanted.auto,
        ring: wanted.ring,
    }
}
