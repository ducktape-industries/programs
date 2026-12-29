//! Which conversations wait for an account of their provider: their ask failed and is asked again, or
//! model holds it and has named it to no node. People keep this standing, so of a conversation that
//! waits for nobody it reads nothing that a step moves. Why no account answers is model's `Standstill`.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ProgramId, QueryCtx};
use abi::open::Open;
use pending_trait::Delivery;

use crate::state::{PARTIALS, PICKS, RETRIES, THREADS};
use crate::{Asking, ProviderWait, ThreadRow, deliveries, metadata_as, model_program, streamed_as};

pub(crate) fn waits(
    ctx: &QueryCtx,
    conversations: &[u64],
) -> Result<Vec<Open<ProviderWait>>, Error> {
    let asked: BTreeSet<u64> = conversations.iter().copied().collect();
    let (asked_again, others) = asked.into_iter().partition(|one| RETRIES.has(ctx, one));
    let mut waiting = with_no_account(ctx, others)?;
    for conversation in asked_again {
        if hears_nothing_yet(ctx, conversation)? {
            waiting.insert(conversation);
        }
    }
    let mut waits = Vec::new();
    for conversation in waiting {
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

fn hears_nothing_yet(ctx: &QueryCtx, conversation: u64) -> Result<bool, Error> {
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

fn with_no_account(ctx: &QueryCtx, conversations: Vec<u64>) -> Result<BTreeSet<u64>, Error> {
    let mut asked_of: BTreeMap<ProgramId, Vec<u64>> = BTreeMap::new();
    for conversation in conversations {
        if let Some(program) = model_program::of_conversation(ctx, conversation)? {
            asked_of.entry(program).or_default().push(conversation);
        }
    }
    let mut waiting = BTreeSet::new();
    for (program, conversations) in asked_of {
        let of_each = |one: &u64| {
            let conversation = *one;
            whatever_it_asks(conversation).map(move |delivery| (conversation, delivery))
        };
        let asked = conversations.iter().flat_map(of_each).collect();
        let held = model_program::waiting(ctx, &program, asked)?;
        for conversation in conversations {
            let may_wait = whatever_it_asks(conversation).any(|one| held.contains(&one));
            let asked_now = match may_wait {
                true => asks_now(ctx, conversation)?,
                false => None,
            };
            if asked_now.is_some_and(|now| held.contains(&now)) {
                waiting.insert(conversation);
            }
        }
    }
    Ok(waiting)
}

fn whatever_it_asks(conversation: u64) -> impl Iterator<Item = Delivery> {
    let answers = deliveries(conversation).into_iter();
    answers.chain([metadata_as(conversation)])
}

fn asks_now(ctx: &QueryCtx, conversation: u64) -> Result<Option<Delivery>, Error> {
    let row = THREADS.get(ctx, &conversation)?;
    Ok(row.and_then(|row| match row.asking {
        Asking::Idle | Asking::Running => None,
        Asking::Learning => Some(metadata_as(conversation)),
        Asking::Asked { .. } => Some(crate::turns::delivered(conversation)),
        Asking::Compacting { .. } => Some(Delivery::Events {
            deliver: streamed_as(conversation),
        }),
    }))
}
