//! Which conversations wait for an account of their provider: their ask failed and is asked again with
//! nothing landed yet, or model holds it and has named it to no node. Why no account of that provider
//! answers, and what ends it, is model's `Standstill` to say.
use std::collections::BTreeSet;

use ::program::{Error, QueryCtx};
use abi::open::Open;

use crate::state::{MODEL_ASKS, PARTIALS, PICKS, RETRIES, THREADS};
use crate::{Asking, ProviderWait, ThreadRow, deliveries, metadata_as};

pub(crate) fn waits(
    ctx: &QueryCtx,
    conversations: &[u64],
) -> Result<Vec<Open<ProviderWait>>, Error> {
    let asked: BTreeSet<u64> = conversations.iter().copied().collect();
    let mut waits = Vec::new();
    for conversation in asked {
        if !is_unanswered(ctx, conversation)? {
            continue;
        }
        let pick = PICKS.get(ctx, &conversation)?;
        waits.extend(pick.map(|pick| {
            Open::of(&ProviderWait {
                conversation,
                provider: pick.service,
            })
        }));
    }
    Ok(waits)
}

fn is_unanswered(ctx: &QueryCtx, conversation: u64) -> Result<bool, Error> {
    if !RETRIES.has(ctx, &conversation) {
        return Ok(MODEL_ASKS.has(ctx, &conversation) && is_at_no_node(ctx, conversation)?);
    }
    let Some(row) = THREADS.get(ctx, &conversation)? else {
        return Ok(false);
    };
    Ok(!row.closed && !reply_began(ctx, &row)?)
}

fn reply_began(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    match row.asking {
        Asking::Idle | Asking::Learning | Asking::Running => Ok(false),
        Asking::Asked { .. } => {
            let reply = PARTIALS.get(ctx, &row.id)?;
            Ok(reply.is_some_and(|reply| reply.next_seq > 0))
        }
        Asking::Compacting { .. } => crate::summaries::began(ctx, row.id),
    }
}

fn is_at_no_node(ctx: &QueryCtx, conversation: u64) -> Result<bool, Error> {
    for delivery in (deliveries(conversation).into_iter()).chain([metadata_as(conversation)]) {
        if crate::model_program::waits(ctx, conversation, delivery)? {
            return Ok(true);
        }
    }
    Ok(false)
}
