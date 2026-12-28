//! Who hears a conversation's reply as its model writes it, and where: at the feed model says its call
//! in, which harness hands on as it is. It is heard by whom the work it is of is told to
//! (`private_work.rs`): everyone, or those who read each private place that work is for.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, QueryCtx, unexpected_reply};
use abi::open::Open;
use conversations_contract::Readers;
use model_wire::forming::{Forming, Hears, Lands};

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
        if !PARTIALS.has(ctx, &conversation) {
            continue;
        }
        if !sight.of_conversation(conversation).sees_now()? {
            continue;
        }
        if let Some(feed) = said_at(ctx, conversation)? {
            feeds.push(Open::of(&LiveFeed {
                conversation,
                reply: crate::replies::number(ctx, conversation)?,
                lane: feed.lane,
                node: feed.node,
                ask: feed.ask,
            }));
        }
    }
    Ok(feeds)
}

fn said_at(
    ctx: &QueryCtx,
    conversation: u64,
) -> Result<Option<model_contract::feed::LiveFeed>, Error> {
    let asked = model_contract::Query::LiveFeed {
        requester: ctx.env().program.clone(),
        delivery: crate::turns::delivered(conversation),
    };
    match ctx.query(model_contract::PROGRAM, &asked)? {
        model_contract::Reply::LiveFeed(feed) => Ok(feed),
        other => Err(unexpected_reply(
            model_contract::PROGRAM,
            "LiveFeed",
            &other,
        )),
    }
}

fn hears(ctx: &QueryCtx, conversation: u64) -> Result<Hears, Error> {
    let mut only: Option<BTreeSet<AccountNumber>> = None;
    let mut places = private_work::now(ctx, conversation)?;
    places.extend(private_work::place_till_noted(ctx, conversation)?);
    for at in places {
        let peers = match sight::readers(ctx, &at) {
            Ok(Readers::Anyone) => continue,
            Ok(Readers::Peers(peers)) => BTreeSet::from_iter(peers),
            Err(_) => return Ok(Hears::Nobody),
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
