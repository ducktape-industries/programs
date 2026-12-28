//! What a channel carries, in the order it was published, and how far each follower was told of it: a
//! page at a time, and the next one only as the last is answered. So a follower that never answers
//! costs one page however much is published, and one that answers again hears only what stands by then.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Range, Reply as Wanted, not_found, wrong_state,
};
use crosspond_contract::{Delivery, LinkId};
use protocol::{Peer, Protocol};
use release_protocol::{Answer, Bundled, Released};
use scheduler_contract::{again_next_block, run_apart};

use crate::rules::{
    PAGE, blob_ids, channel_name, crosspond, from_crosspond, from_their_release, open, own_account,
    told_as,
};
use crate::state::{
    ANSWERS, BUNDLES, CARRIES, CAUGHT_UP_TO, IDLE_FOLLOWERS, PUBLISHED, Place, SUBSCRIBERS,
    TOLD_TO, Told,
};
use crate::upgrade::{THOSE_WHO_BEGAN, has_walked};
use crate::{Answered, Op, Published, Took, checksum};

const BEFORE_THE_FIRST: Place = (0, 0);

type Follower = (String, LinkId);

pub(crate) fn last_place(ctx: &QueryCtx, channel: &str) -> Result<Option<Place>, Error> {
    let newest_first = CARRIES.prefix_of(&channel.to_owned()).reverse().limit(1);
    let last = CARRIES.scan(ctx, newest_first)?.pop();
    Ok(last.map(|(_, place)| place))
}

pub(crate) fn carry_release(
    ctx: &ExecCtx,
    channel: &str,
    n: u64,
    replaced: Option<u64>,
) -> Result<(), Error> {
    if let Some(last) = last_place(ctx, channel)? {
        take_back_a_word(ctx, channel, last);
    }
    if let Some(older) = replaced {
        CARRIES.remove(ctx, &(channel.to_owned(), (older, 0)));
    }
    CARRIES.insert(ctx, &(channel.to_owned(), (n, 0)));
    Ok(())
}

pub(crate) fn carry_word(ctx: &ExecCtx, channel: &str, last: Place) {
    let (n, words) = last;
    take_back_a_word(ctx, channel, last);
    CARRIES.insert(ctx, &(channel.to_owned(), (n, words + 1)));
}

fn take_back_a_word(ctx: &ExecCtx, channel: &str, place: Place) {
    let is_a_word = place.1 > 0;
    if is_a_word {
        CARRIES.remove(ctx, &(channel.to_owned(), place));
    }
}

pub(crate) fn every_follower_has_its_place(ctx: &QueryCtx) -> Result<(), Error> {
    if has_walked(ctx, THOSE_WHO_BEGAN)? {
        return Ok(());
    }
    Err(wrong_state(
        "release was updated just now and still reads how far each follower was told, so what is published meanwhile could pass one by: send this again in a few minutes",
    ))
}

pub(crate) fn followed(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
    from_their_release(peer, "follows a channel here")?;
    channel_name(&channel)?;
    let follower = (channel, peer.link);
    SUBSCRIBERS.insert(ctx, &follower);
    if !has_walked(ctx, THOSE_WHO_BEGAN)? {
        CAUGHT_UP_TO.put(ctx, &follower, &None);
        return Ok(());
    }
    tell_from_the_first(ctx, &follower)?;
    catch_up(ctx, follower.0, follower.1)
}

pub(crate) fn unfollowed(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
    from_their_release(peer, "stops following a channel here")?;
    let follower = (channel, peer.link);
    let page_under_way = TOLD_TO
        .get(ctx, &follower)?
        .is_some_and(|told| told.awaits.is_some());
    match page_under_way {
        true => {
            unsubscribe(ctx, &follower);
            Ok(())
        }
        false => forget(ctx, &follower),
    }
}

fn unsubscribe(ctx: &ExecCtx, follower: &Follower) {
    SUBSCRIBERS.remove(ctx, follower);
    CAUGHT_UP_TO.remove(ctx, follower);
}

fn forget(ctx: &ExecCtx, follower: &Follower) -> Result<(), Error> {
    unsubscribe(ctx, follower);
    keep_told(ctx, follower, None)
}

pub(crate) fn tell_from_the_first(ctx: &ExecCtx, follower: &Follower) -> Result<(), Error> {
    let told = TOLD_TO.get(ctx, follower)?;
    let from_the_first = Told {
        up_to: BEFORE_THE_FIRST,
        awaits: told.and_then(|told| told.awaits),
    };
    keep_told(ctx, follower, Some(&from_the_first))
}

pub(crate) fn keep_told(
    ctx: &ExecCtx,
    follower: &Follower,
    told: Option<&Told>,
) -> Result<(), Error> {
    let idle_at = |told: &Told| {
        let (channel, link) = follower.clone();
        told.awaits.is_none().then_some((channel, told.up_to, link))
    };
    let before = TOLD_TO.get(ctx, follower)?;
    if let Some(idle) = before.as_ref().and_then(idle_at) {
        IDLE_FOLLOWERS.remove(ctx, &idle);
    }
    match told {
        Some(told) => TOLD_TO.put(ctx, follower, told),
        None => TOLD_TO.remove(ctx, follower),
    }
    if let Some(idle) = told.and_then(idle_at) {
        IDLE_FOLLOWERS.insert(ctx, &idle);
    }
    Ok(())
}

pub(crate) fn send(ctx: &ExecCtx, channel: String, n: u64) -> Result<(), Error> {
    let Some(last) = last_place(ctx, &channel)? else {
        return Ok(());
    };
    let place = last.min((n, 0));
    tell_those_behind(ctx, &channel.clone(), place, &Op::Send { channel, n })
}

pub(crate) fn send_bundle(ctx: &ExecCtx, channel: String) -> Result<(), Error> {
    let Some(last) = last_place(ctx, &channel)? else {
        return Ok(());
    };
    tell_those_behind(ctx, &channel.clone(), last, &Op::SendBundle { channel })
}

fn tell_those_behind(
    ctx: &ExecCtx,
    channel: &str,
    place: Place,
    next_run: &Op,
) -> Result<(), Error> {
    let mut left = PAGE;
    for link in idle_behind(ctx, channel, place, PAGE)? {
        left -= tell(ctx, &(channel.to_owned(), link), left)?;
        if left == 0 {
            break;
        }
    }
    match idle_behind(ctx, channel, place, 1)?.is_empty() {
        true => Ok(()),
        false => again_next_block(ctx, next_run),
    }
}

fn idle_behind(
    ctx: &QueryCtx,
    channel: &str,
    place: Place,
    most: u64,
) -> Result<Vec<LinkId>, Error> {
    let channel = channel.to_owned();
    let behind = Range {
        end: Some(IDLE_FOLLOWERS.key(&(channel.clone(), place))),
        ..IDLE_FOLLOWERS.prefix_of(&channel)
    };
    let idle = IDLE_FOLLOWERS.scan(ctx, behind.limit(most))?.into_iter();
    Ok(idle.map(|(_, _, link)| link).collect())
}

pub(crate) fn catch_up(ctx: &ExecCtx, channel: String, link: LinkId) -> Result<(), Error> {
    tell(ctx, &(channel, link), PAGE)?;
    Ok(())
}

pub(crate) fn catch_up_apart(ctx: &ExecCtx, (channel, link): Follower) {
    let next_page = Op::CatchUp { channel, link };
    run_apart(ctx, ctx.env().program.clone(), abi::encode(&next_page));
}

fn tell(ctx: &ExecCtx, follower: &Follower, most: u64) -> Result<u64, Error> {
    let told = TOLD_TO.get(ctx, follower)?;
    let Some(told) = told.filter(|told| told.awaits.is_none()) else {
        return Ok(0);
    };
    let (channel, link) = follower;
    let still_follows = SUBSCRIBERS.has(ctx, follower) && open(ctx, *link)?;
    if !still_follows {
        forget(ctx, follower)?;
        return Ok(0);
    }
    let onward = CARRIES
        .prefix_of(channel)
        .after(CARRIES.key(&(channel.clone(), told.up_to)));
    let page = CARRIES.scan(ctx, onward.limit(most))?;
    let Some(&(_, last)) = page.last() else {
        return Ok(0);
    };
    let account = own_account(ctx)?;
    for &(_, place) in &page {
        match place {
            (n, 0) => tell_release(ctx, follower, n, account)?,
            word => tell_word(ctx, follower, word, account)?,
        }
    }
    let one_page_under_way = Told {
        up_to: last,
        awaits: Some(last),
    };
    keep_told(ctx, follower, Some(&one_page_under_way))?;
    Ok(page.len() as u64)
}

fn tell_release(
    ctx: &ExecCtx,
    (channel, link): &Follower,
    n: u64,
    account: AccountNumber,
) -> Result<(), Error> {
    let published = PUBLISHED
        .get(ctx, &(channel.clone(), n))?
        .ok_or_else(|| not_found(format!("no release {n} of {channel}")))?;
    let released = &published.released;
    let blobs = released.what.blobs().into_iter();
    let offer = crosspond_contract::Op::Offer {
        link: *link,
        port: release_protocol::Op::ROLE.to_owned(),
        blobs: blobs.map(|code| (code.blob, code.len)).collect(),
    };
    ctx.emit(crosspond(ctx)?, &offer, Wanted::None);
    withdraw_older(ctx, *link, &published)?;
    let answered = told_as(|delivery| Op::Taken {
        channel: channel.clone(),
        link: *link,
        n,
        delivery,
    });
    let told = checksum::told(ctx, *link, released)?;
    release_protocol::send(ctx, *link, &told, account, Some(answered))?;
    Ok(())
}

fn withdraw_older(ctx: &ExecCtx, link: LinkId, published: &Published) -> Result<(), Error> {
    let released = &published.released;
    let subject = (released.channel.clone(), link, released.what.subject());
    let last_told = ANSWERS.get(ctx, &subject)?.map(|answered| answered.n);
    let carried_now = blob_ids(&released.what);
    let mut gone = Vec::new();
    for older in published.replaced.into_iter().chain(last_told) {
        if let Some(older) = PUBLISHED.get(ctx, &(released.channel.clone(), older))? {
            gone.extend(blob_ids(&older.released.what));
        }
    }
    gone.retain(|blob| !carried_now.contains(blob));
    if gone.is_empty() {
        return Ok(());
    }
    let withdraw = crosspond_contract::Op::Withdraw {
        link,
        port: release_protocol::Op::ROLE.to_owned(),
        blobs: gone,
    };
    ctx.emit(crosspond(ctx)?, &withdraw, Wanted::None);
    Ok(())
}

fn tell_word(
    ctx: &ExecCtx,
    (channel, link): &Follower,
    (n, word): Place,
    account: AccountNumber,
) -> Result<(), Error> {
    let said = BUNDLES
        .get(ctx, channel)?
        .ok_or_else(|| not_found(format!("nothing was said of what {channel} carries")))?;
    let answered = told_as(|delivery| Op::BundleTaken {
        channel: channel.clone(),
        link: *link,
        n,
        word,
        delivery,
    });
    let told = release_protocol::Op::Bundled(Bundled {
        channel: channel.clone(),
        note: said.note,
    });
    release_protocol::send(ctx, *link, &told, account, Some(answered))?;
    Ok(())
}

pub(crate) fn taken(
    ctx: &ExecCtx,
    follower: Follower,
    n: u64,
    delivery: Delivery,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let (channel, link) = &follower;
    if let Some(published) = PUBLISHED.get(ctx, &(channel.clone(), n))? {
        let taken = match delivery.result.map(|bytes| abi::decode::<Answer>(&bytes)) {
            Ok(Ok(Answer::Arrival(taken))) => Ok(taken.into()),
            Ok(Ok(other)) => Err(format!("it answered {other:?} to a release")),
            Ok(Err(refusal)) | Err(refusal) => Err(refusal.sentence),
        };
        keep_answer(ctx, *link, &published.released, taken)?;
    }
    page_is_answered(ctx, follower, (n, 0))
}

fn keep_answer(
    ctx: &ExecCtx,
    link: LinkId,
    released: &Released,
    taken: Result<Took, String>,
) -> Result<(), Error> {
    let subject = released.what.subject();
    let key = (released.channel.clone(), link, subject.clone());
    let newer = ANSWERS
        .get(ctx, &key)?
        .is_some_and(|kept| kept.n > released.n);
    if newer {
        return Ok(());
    }
    let answered = Answered {
        link,
        subject,
        n: released.n,
        height: ctx.env().height,
        taken,
    };
    ANSWERS.put(ctx, &key, &answered);
    Ok(())
}

pub(crate) fn word_taken(ctx: &ExecCtx, follower: Follower, word: Place) -> Result<(), Error> {
    from_crosspond(ctx)?;
    page_is_answered(ctx, follower, word)
}

fn page_is_answered(ctx: &ExecCtx, follower: Follower, place: Place) -> Result<(), Error> {
    let told = TOLD_TO.get(ctx, &follower)?;
    let Some(told) = told.filter(|told| told.awaits == Some(place)) else {
        return Ok(());
    };
    let idle = Told {
        awaits: None,
        ..told
    };
    keep_told(ctx, &follower, Some(&idle))?;
    let is_behind = Some(idle.up_to) < last_place(ctx, &follower.0)?;
    if is_behind {
        catch_up_apart(ctx, follower);
    }
    Ok(())
}
