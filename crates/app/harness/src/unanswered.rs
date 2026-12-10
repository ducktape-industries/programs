//! Each agent's inputs said to it (a mention or a direct message) until it posts or
//! reacts in their place: what a conversation still holds when it closes goes to the agent and reaches
//! its live conversation for each place, in one input naming the conversation, its closer and block.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, not_found, unexpected_reply};
use identity_contract::AccountNumber;
use store::PageRequest;

use crate::agents::{places_of, running, sender_words, thread};
use crate::conversations::route;
use crate::resume;
use crate::state::{
    Closing, PLACES, QUEUED, Queued, THREADS, UNANSWERED, UNANSWERED_CLOSED, UNANSWERED_HELD,
    UNANSWERED_UNHEARD,
};
use crate::turns::say;
use crate::{Body, Closed, Envelope, HeardInput, Op, Place, ThreadRow, Via};

pub(crate) fn kept(
    ctx: &ExecCtx,
    agent: AccountNumber,
    seq: u64,
    row: &conversations::MsgRow,
    envelope: &Envelope,
    at: u64,
) {
    let queued = Queued {
        channel: crate::rooms::room(row).clone(),
        thread: row.thread,
        envelope: envelope.clone(),
        held_by: Some(at),
    };
    QUEUED.put(ctx, &(agent, seq), &queued);
    UNANSWERED_HELD.insert(ctx, &(at, agent, seq));
}

pub(crate) fn closing(ctx: &ExecCtx, closed: u64) -> Result<(), Error> {
    let by = sender_words(ctx);
    let height = ctx.env().height;
    for (_, agent, seq) in UNANSWERED_HELD.scan(ctx, UNANSWERED_HELD.prefix_of(&closed))? {
        let closing = Closing {
            thread: closed,
            by: by.clone(),
            height,
        };
        UNANSWERED_CLOSED.put(ctx, &(agent, seq), &closing);
    }
    Ok(())
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    agent: AccountNumber,
    channel: &str,
    thread: Option<u64>,
) -> Result<(), Error> {
    for ((_, seq), _) in UNANSWERED.scan(ctx, UNANSWERED.prefix_of(&agent))? {
        moved_from_text(ctx, agent, seq)?;
    }
    for ((_, seq), queued) in QUEUED.scan(ctx, QUEUED.prefix_of(&agent))? {
        let in_room = queued.channel == channel;
        let in_place = queued.thread.is_none_or(|root| Some(root) == thread);
        let here = in_room && in_place;
        if !here {
            continue;
        }
        QUEUED.remove(ctx, &(agent, seq));
        UNANSWERED_UNHEARD.remove(ctx, &(agent, seq));
        UNANSWERED_CLOSED.remove(ctx, &(agent, seq));
        if let Some(at) = queued.held_by {
            UNANSWERED_HELD.remove(ctx, &(at, agent, seq));
        }
    }
    Ok(())
}

pub(crate) fn reacted(
    ctx: &ExecCtx,
    agent: AccountNumber,
    channel: &str,
    seq: u64,
) -> Result<(), Error> {
    let asked = conversations::Query::MessagesAroundAt {
        at: crate::rooms::address_of(channel)?,
        seq,
        viewer: Vec::new(),
        page: store::PageRequest {
            after: None,
            limit: Some(0),
        },
    };
    let rows = match crate::reading::said_for(ctx, agent, &asked)? {
        conversations::Reply::Messages(rows) => rows,
        other => {
            return Err(unexpected_reply(
                conversations::PROGRAM,
                "MessagesAround",
                &other,
            ));
        }
    };
    let Some(row) = rows.into_iter().find(|row| row.seq == seq) else {
        return Ok(());
    };
    answered(ctx, agent, channel, row.thread)
}

pub(crate) fn moved(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, agent, seq) in UNANSWERED_HELD.scan(ctx, UNANSWERED_HELD.prefix_of(&from))? {
        UNANSWERED_HELD.remove(ctx, &(from, agent, seq));
        let Some(mut queued) = queued(ctx, agent, seq)? else {
            continue;
        };
        UNANSWERED_HELD.insert(ctx, &(to, agent, seq));
        queued.held_by = Some(to);
        QUEUED.put(ctx, &(agent, seq), &queued);
    }
    Ok(())
}

pub(crate) fn returned(ctx: &ExecCtx, closed: &ThreadRow) -> Result<(), Error> {
    for (_, agent, seq) in UNANSWERED_HELD.scan(ctx, UNANSWERED_HELD.prefix_of(&closed.id))? {
        UNANSWERED_HELD.remove(ctx, &(closed.id, agent, seq));
        let Some(mut queued) = queued(ctx, agent, seq)? else {
            continue;
        };
        queued.held_by = None;
        QUEUED.put(ctx, &(agent, seq), &queued);
        UNANSWERED_UNHEARD.insert(ctx, &(agent, seq));
    }
    deliver(ctx, closed.agent)
}

pub(crate) fn deliver(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    let unheard = UNANSWERED_UNHEARD.scan(ctx, UNANSWERED_UNHEARD.prefix_of(&agent))?;
    if unheard.is_empty() {
        return Ok(());
    }
    let Some(runs) = running(ctx, agent)? else {
        return Ok(());
    };
    let mut reached: BTreeMap<u64, Vec<(u64, Queued)>> = BTreeMap::new();
    for (_, seq) in unheard {
        let Some(queued) = queued(ctx, agent, seq)? else {
            UNANSWERED_UNHEARD.remove(ctx, &(agent, seq));
            UNANSWERED_CLOSED.remove(ctx, &(agent, seq));
            continue;
        };
        let places = places_of(&queued.channel, queued.thread)?;
        let place = Place::at(&queued.channel, None)?.key();
        let (row, at, _) = route(ctx, &runs, &places, place)?;
        THREADS.put(ctx, &row.id, &row);
        PLACES.put(ctx, &(agent, at), &row.id);
        reached.entry(row.id).or_default().push((seq, queued));
    }
    for (id, items) in reached {
        let mut row = thread(ctx, id)?;
        let mut told = Vec::new();
        for (seq, queued) in &items {
            let closed = UNANSWERED_CLOSED
                .get(ctx, &(agent, *seq))?
                .map(|closing| Closed {
                    thread: closing.thread,
                    by: closing.by,
                    height: closing.height,
                });
            told.push(HeardInput {
                envelope: queued.envelope.clone(),
                via: Via::Queue { closed },
            });
        }
        say(ctx, &mut row, Body::Heard { items: told })?;
        THREADS.put(ctx, &id, &row);
        resume::heard(ctx, id)?;
        for (seq, mut queued) in items {
            queued.held_by = Some(id);
            QUEUED.put(ctx, &(agent, seq), &queued);
            UNANSWERED_HELD.insert(ctx, &(id, agent, seq));
            UNANSWERED_UNHEARD.remove(ctx, &(agent, seq));
            UNANSWERED_CLOSED.remove(ctx, &(agent, seq));
        }
        let resume = Op::Resume { thread: id };
        ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    }
    Ok(())
}

pub(crate) fn move_queued(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let first = PageRequest {
        after: None,
        limit: Some(limit.max(1)),
    };
    let kept_as_text = UNANSWERED.range(ctx, &first)?.items;
    if kept_as_text.is_empty() {
        return Err(not_found("no notice queue row kept as text is left"));
    }
    for ((agent, seq), _) in kept_as_text {
        moved_from_text(ctx, agent, seq)?;
    }
    Ok(())
}

fn queued(ctx: &ExecCtx, agent: AccountNumber, seq: u64) -> Result<Option<Queued>, Error> {
    match QUEUED.get(ctx, &(agent, seq))? {
        Some(queued) => Ok(Some(queued)),
        None => moved_from_text(ctx, agent, seq),
    }
}

fn moved_from_text(ctx: &ExecCtx, agent: AccountNumber, seq: u64) -> Result<Option<Queued>, Error> {
    let Some(kept_as_text) = UNANSWERED.get(ctx, &(agent, seq))? else {
        return Ok(None);
    };
    let Some(envelope) = crate::agents::envelope_again(ctx, seq)? else {
        UNANSWERED.remove(ctx, &(agent, seq));
        UNANSWERED_UNHEARD.remove(ctx, &(agent, seq));
        UNANSWERED_CLOSED.remove(ctx, &(agent, seq));
        if let Some(at) = kept_as_text.held_by {
            UNANSWERED_HELD.remove(ctx, &(at, agent, seq));
        }
        return Ok(None);
    };
    UNANSWERED.remove(ctx, &(agent, seq));
    let queued = Queued {
        channel: kept_as_text.channel,
        thread: kept_as_text.thread,
        envelope,
        held_by: kept_as_text.held_by,
    };
    QUEUED.put(ctx, &(agent, seq), &queued);
    Ok(Some(queued))
}
