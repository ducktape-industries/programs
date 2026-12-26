//! What a publisher says once it has published all it means to: that what the channel carries goes
//! together. The word names no release, so a network hears it only once every release was told to all
//! who follow, and one a newer release came after is told to nobody.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, not_found};
use crosspond_contract::LinkId;
use release_protocol::Bundled;
use scheduler_contract::again_next_block;

use crate::Op;
use crate::rules::{PAGE, channel_name, followers_after, open, own_account, release_holder};
use crate::state::{BUNDLED_TO, BUNDLES, CAUGHT_UP_TO, NEXT_IN, PUBLISHED, SENT_TO, Said};

pub(crate) fn bundle(ctx: &ExecCtx, channel: String, note: String) -> Result<(), Error> {
    channel_name(&channel)?;
    let nothing = || not_found(format!("{channel} carries no release yet"));
    let n = last_release(ctx, &channel)?.ok_or_else(nothing)?;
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
    BUNDLED_TO.put(ctx, &channel, &None);
    send_bundle(ctx, channel)
}

fn last_release(ctx: &QueryCtx, channel: &str) -> Result<Option<u64>, Error> {
    let next = NEXT_IN.get(ctx, &channel.to_owned())?;
    Ok(next.map(|next| next - 1).filter(|last| *last > 0))
}

/// The word on the channel as it stands, none where it carries something newer than what it was said of.
fn newest_word(ctx: &QueryCtx, channel: &str) -> Result<Option<Bundled>, Error> {
    let last = last_release(ctx, channel)?;
    let channel = channel.to_owned();
    let said = BUNDLES.get(ctx, &channel)?;
    let stands = said.filter(|said| Some(said.n) == last);
    Ok(stands.map(|Said { note, .. }| Bundled { channel, note }))
}

/// The next page of the followers that hear the word. While a release is still told to them the word
/// waits, and the last page of the release goes on with it (`rules::send`).
pub(crate) fn send_bundle(ctx: &ExecCtx, channel: String) -> Result<(), Error> {
    let Some(after) = BUNDLED_TO.get(ctx, &channel)? else {
        return Ok(());
    };
    let Some(bundled) = newest_word(ctx, &channel)? else {
        BUNDLED_TO.remove(ctx, &channel);
        return Ok(());
    };
    let still_told = SENT_TO.scan(ctx, SENT_TO.prefix_of(&channel).limit(1))?;
    if !still_told.is_empty() {
        return Ok(());
    }
    let links = followers_after(ctx, &channel, after)?;
    let account = own_account(ctx)?;
    for link in &links {
        let is_still_told_the_releases = CAUGHT_UP_TO.has(ctx, &(channel.clone(), *link));
        let hears_it = !is_still_told_the_releases && open(ctx, *link)?;
        if hears_it {
            tell(ctx, *link, &bundled, account)?;
        }
    }
    let full = links.len() as u64 == PAGE;
    match links.last() {
        Some(last) if full => {
            BUNDLED_TO.put(ctx, &channel, &Some(*last));
            again_next_block(ctx, &Op::SendBundle { channel })
        }
        _ => {
            BUNDLED_TO.remove(ctx, &channel);
            Ok(())
        }
    }
}

/// What a network that was just told every newest release of the channel hears last.
pub(crate) fn tell_newest(
    ctx: &ExecCtx,
    link: LinkId,
    channel: &str,
    account: AccountNumber,
) -> Result<(), Error> {
    match newest_word(ctx, channel)? {
        Some(bundled) => tell(ctx, link, &bundled, account),
        None => Ok(()),
    }
}

fn tell(
    ctx: &ExecCtx,
    link: LinkId,
    bundled: &Bundled,
    account: AccountNumber,
) -> Result<(), Error> {
    let told = release_protocol::Op::Bundled(bundled.clone());
    release_protocol::send(ctx, link, &told, account, None)?;
    Ok(())
}
