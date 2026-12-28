//! What a publisher says once it has published all it means to: that what the channel carries goes
//! together. The word names no release, so it has the last place of what the channel carries, and a
//! newer release takes it back.
use ::program::{Error, ExecCtx, Principal, not_found};

use crate::rules::{channel_name, release_holder};
use crate::state::{BUNDLES, PUBLISHED, Said};
use crate::telling;

pub(crate) fn bundle(ctx: &ExecCtx, channel: String, note: String) -> Result<(), Error> {
    channel_name(&channel)?;
    telling::every_follower_has_its_place(ctx)?;
    let nothing = || not_found(format!("{channel} carries no release yet"));
    let last = telling::last_place(ctx, &channel)?.ok_or_else(nothing)?;
    let (n, _) = last;
    let newest = PUBLISHED.get(ctx, &(channel.clone(), n))?;
    let published_by = newest.and_then(|newest| newest.by);
    let sender = ctx.env().sender.as_ref().and_then(Principal::account);
    let published_it = sender.is_some() & (published_by == sender);
    if !published_it {
        release_holder(ctx, "says that what a channel carries goes together")?;
    }
    let said = Said { n, note };
    if BUNDLES.get(ctx, &channel)?.as_ref() == Some(&said) {
        return Ok(());
    }
    BUNDLES.put(ctx, &channel, &said);
    telling::carry_word(ctx, &channel, last);
    telling::send_bundle(ctx, channel)
}
