//! What becomes of a post read as it was written, told by the rows of one block: whoever shows it asks
//! nobody else, so no two answers of different blocks can say that it is gone while it lands.
use ::program::{Error, QueryCtx};
use abi::open::Open;

use crate::post_input::call_of;
use crate::state::{CALLS, PARTIALS, POST_ORIGINS, POST_PLACES};
use crate::{CallState, LiveFeed, PostFate, PostHeard};

pub(crate) fn fates(ctx: &QueryCtx, posts: Vec<PostHeard>) -> Result<Vec<Open<PostFate>>, Error> {
    let fates = posts.iter().map(|post| fate(ctx, post));
    fates.map(|fate| fate.map(|fate| Open::of(&fate))).collect()
}

// a call taken back may have posted before it was, and so may one that failed
pub(crate) fn fate(ctx: &QueryCtx, post: &PostHeard) -> Result<PostFate, Error> {
    let Some((conversation, call)) = call_of(&post.message) else {
        return Ok(PostFate::BrokeOff);
    };
    let key = (conversation, call.to_owned());
    let state = CALLS.get(ctx, &key)?.map(|call| call.state);
    Ok(match state {
        Some(CallState::Voided { .. }) => PostFate::Withdrawn,
        Some(CallState::Showing | CallState::Relaying | CallState::Writing) => PostFate::Forms,
        _ if POST_ORIGINS.has(ctx, &post.message) => PostFate::Posted,
        // its words were handed to the conversation that talks there, whose post they are
        Some(CallState::Done { failed: false, .. }) => PostFate::Withdrawn,
        Some(CallState::Done { failed: true, .. }) => PostFate::Failed,
        None if crate::light::is_answer(call) => {
            let stands = crate::unsettled::stand(ctx, conversation, call)?;
            match stands || crate::talks::is_answering(ctx, conversation)? {
                true => PostFate::Forms,
                false => PostFate::BrokeOff,
            }
        }
        None if may_be_called(ctx, &key, post.feed.as_ref())? => PostFate::Forms,
        None => PostFate::BrokeOff,
    })
}

/// Whether the reply that says the post is being written, or is one this node has yet to come to.
fn may_be_called(
    ctx: &QueryCtx,
    key: &(u64, String),
    heard: Option<&LiveFeed>,
) -> Result<bool, Error> {
    let conversation = key.0;
    let is_written = PARTIALS.has(ctx, &conversation);
    let Some(heard) = heard else {
        return Ok(is_written && POST_PLACES.has(ctx, key));
    };
    let now = crate::replies::number(ctx, conversation)?;
    if heard.reply > now {
        return Ok(true);
    }
    Ok(is_written && (heard.reply == now || is_said_at(ctx, heard)?))
}

// a reply that lands anew has another number at the feed it is said at already
fn is_said_at(ctx: &QueryCtx, heard: &LiveFeed) -> Result<bool, Error> {
    let now = crate::heard_live::said_at(ctx, heard.conversation)?;
    Ok(now.is_some_and(|now| {
        let reply = heard.reply;
        LiveFeed { reply, ..now } == *heard
    }))
}
