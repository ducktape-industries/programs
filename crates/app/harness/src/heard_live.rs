//! Who hears a conversation's reply as its model writes it, and where: at the feed model says its call
//! in, which harness hands on as it is. It is heard by whom the work it is of is told to
//! (`private_work.rs`): everyone, or those who read each private place that work is for. A talk's
//! (`talks`) is said encrypted, so it is no feed of theirs and is told to its person alone, in the `sealed-talk`
//! trait.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, QueryCtx, code};
use abi::open::Open;
use harness_provider_trait::Feed;
use model_wire::forming::{Forming, Hears, Lands};
use resource_trait::Readers;

use crate::sight::Sight;
use crate::state::PARTIALS;
use crate::{LiveFeed, private_work, sight};

pub(crate) fn forming(ctx: &QueryCtx, conversation: u64) -> Result<Forming, Error> {
    Ok(Forming {
        lands: Lands::Whole,
        hears: hears(ctx, conversation)?,
    })
}

pub(crate) fn feeds(
    ctx: &QueryCtx,
    sight: &Sight,
    conversations: Vec<u64>,
) -> Result<Vec<Open<LiveFeed>>, Error> {
    let mut feeds = Vec::new();
    for conversation in conversations {
        if !is_forming_open(ctx, conversation) {
            continue;
        }
        if !sight.of_conversation(conversation).sees_now()? {
            continue;
        }
        if let Some(feed) = said_at(ctx, conversation)? {
            feeds.push(Open::of(&feed));
        }
    }
    Ok(feeds)
}

/// Whether a conversation writes a reply now that is said in the clear.
pub(crate) fn is_forming_open(ctx: &QueryCtx, conversation: u64) -> bool {
    PARTIALS.has(ctx, &conversation) && !crate::talks::is_talk(ctx, conversation)
}

/// Where the reply that a talk's agent writes now is said, encrypted.
pub(crate) fn of_a_talk(
    ctx: &QueryCtx,
    talk: u64,
) -> Result<Option<agents_trait::LiveFeed>, Error> {
    if !PARTIALS.has(ctx, &talk) {
        return Ok(None);
    }
    Ok(said_at(ctx, talk)?.map(agents_trait::LiveFeed::from))
}

/// Where the reply of a conversation that writes one is said.
pub(crate) fn said_at(ctx: &QueryCtx, conversation: u64) -> Result<Option<LiveFeed>, Error> {
    let delivered = crate::turns::delivered(ctx, conversation);
    let feed = match crate::model_program::feed(ctx, conversation, delivered) {
        Err(refused) if refused.code == code::UNSUPPORTED => None,
        said => said?,
    };
    let Some(Feed { lane, node, ask }) = feed else {
        return Ok(None);
    };
    Ok(Some(LiveFeed {
        conversation,
        reply: crate::replies::number(ctx, conversation)?,
        lane,
        node,
        ask,
    }))
}

fn hears(ctx: &QueryCtx, conversation: u64) -> Result<Hears, Error> {
    let mut only: Option<BTreeSet<AccountNumber>> = None;
    let mut places = private_work::now(ctx, conversation)?;
    places.extend(private_work::place_till_noted(ctx, conversation)?);
    for at in places {
        let peers = match sight::readers(ctx, &at) {
            Ok(Some(Readers::Anyone)) => continue,
            Ok(Some(Readers::Peers(peers))) => BTreeSet::from_iter(peers),
            Ok(None) | Err(_) => return Ok(Hears::Nobody),
        };
        only = Some(match only {
            Some(others) => &others & &peers,
            None => peers,
        });
    }
    Ok(match only {
        None => Hears::Everyone,
        Some(only) if only.is_empty() => Hears::Nobody,
        Some(only) => Hears::Accounts(only.into_iter().collect()),
    })
}
