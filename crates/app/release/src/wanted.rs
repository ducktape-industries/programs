//! A channel followed by the network that publishes it, not by a link to it: at once over a link that
//! carries packets, else kept as a wish, carried out as crosspond announces such a link. Dropped, it is
//! followed over none of that network's links any more.
use ::program::{Error, ExecCtx, QueryCtx};
use awaits_contract::{Ending, Ends as _, Unhindered};
use crosspond_contract::Linked;

use crate::rules::{self, Subscribing};
use crate::state::{WANTED, WANTED_AUTO};
use crate::{LinkId, NetworkId, PageRequest, PageResponse, Wanted};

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
    rules::hear_of_links(ctx)?;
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
    for link in rules::links_to(ctx, key.0)? {
        rules::unfollow(ctx, link, key.1.clone())?;
    }
    Ok(())
}

/// Follows each channel wanted of a network, as its link's other end is known.
pub(crate) fn linked(ctx: &ExecCtx, Linked { link, network }: Linked) -> Result<(), Error> {
    for (key, wanted) in WANTED.scan(ctx, WANTED.prefix_of(&network).limit(rules::PAGE))? {
        rules::begin_to_follow(ctx, over(link, wanted))?;
        forget(ctx, &key)?;
    }
    Ok(())
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Wanted>, Error> {
    let page = WANTED.range(ctx, &page.bounded(rules::PAGE))?;
    Ok(page.map(|(_, wanted)| wanted))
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
