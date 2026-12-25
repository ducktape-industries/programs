//! Every read: an agent, a thread, an agent's threads (alone or with topic and tally) and bound
//! ones, a transcript or a span of it from a frame on, held input, tool calls or one call, the tool
//! catalog, a place's last thread, withheld frames by size, a streaming reply, a topic, last turn.
use ::program::{Error, QueryCtx, corrupt};
use identity_contract::AccountNumber;
use store::{PageRequest, PageResponse, PageRows};

use crate::state::{
    ALSO, BOUND, BY_AGENT, CALL_ENDS, CALLS, FRAMES, HELD, LAST_TURNS, PLACES, TALLIES, THREADS,
    TOPICS, WITHHELD,
};
use crate::{
    Body, BoundPlaces, CallRow, Conversation, Frame, Partial, ThreadRow, WhenNoted, WithheldFrame,
};

pub(crate) fn partial(ctx: &QueryCtx, thread: u64) -> Result<Option<Partial>, Error> {
    crate::replies::read(ctx, thread)
}

pub(crate) fn topic(ctx: &QueryCtx, thread: u64) -> Result<Option<String>, Error> {
    TOPICS.get(ctx, &thread)
}

pub(crate) fn last_turn(ctx: &QueryCtx, thread: u64) -> Result<Option<u64>, Error> {
    LAST_TURNS.get(ctx, &thread)
}

pub(crate) fn thread(ctx: &QueryCtx, id: u64) -> Result<Option<ThreadRow>, Error> {
    THREADS.get(ctx, &id)
}

fn named(ctx: &QueryCtx, id: u64, what: &str) -> Result<ThreadRow, Error> {
    THREADS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt("thread", &id.to_be_bytes(), what))
}

pub(crate) fn threads(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<ThreadRow>, Error> {
    BY_AGENT
        .range_of(ctx, &agent, page)?
        .try_map(|(_, key)| named(ctx, u64::MAX - key, "an agent names a thread that is gone"))
}

pub(crate) fn conversations(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Conversation>, Error> {
    BY_AGENT.range_of(ctx, &agent, page)?.try_map(|(_, key)| {
        let id = u64::MAX - key;
        let row = named(ctx, id, "an agent names a thread that is gone")?;
        Ok(Conversation {
            row,
            topic: TOPICS.get(ctx, &id)?,
            tally: TALLIES.get(ctx, &id)?,
        })
    })
}

pub(crate) fn bound(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<ThreadRow>, Error> {
    BOUND.range_of(ctx, &agent, page)?.try_map(|(_, binding)| {
        named(
            ctx,
            binding.thread,
            "a bound place names a thread that is gone",
        )
    })
}

pub(crate) fn frames(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageResponse<Frame>, Error> {
    Ok(FRAMES.range_of(ctx, &thread, page)?.map(|(_, frame)| frame))
}

pub(crate) fn frames_from(
    ctx: &QueryCtx,
    thread: u64,
    from: u64,
    page: &PageRequest,
) -> Result<PageResponse<Frame>, Error> {
    let listing = page.listing(ctx, FRAMES.key(&thread))?;
    let mut scan = listing.scan_ahead(&FRAMES.key(&thread));
    scan.start = scan.start.max(FRAMES.key(&(thread, from)));
    let rows = FRAMES
        .scan(ctx, scan)?
        .into_iter()
        .map(|(key, frame)| (FRAMES.key(&key), frame));
    Ok(listing.reply(rows))
}

pub(crate) fn calls(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageResponse<CallRow>, Error> {
    Ok(CALLS.range_of(ctx, &thread, page)?.map(|(_, call)| call))
}

pub(crate) fn call(ctx: &QueryCtx, thread: u64, call: String) -> Result<Option<CallRow>, Error> {
    CALLS.get(ctx, &(thread, call))
}

pub(crate) fn call_end(
    ctx: &QueryCtx,
    thread: u64,
    call: String,
) -> Result<WhenNoted<Option<Frame>>, Error> {
    match CALL_ENDS.get(ctx, &(thread, call))? {
        Some(said) => Ok(WhenNoted::Noted(FRAMES.get(ctx, &(thread, said))?)),
        None => crate::moments::when_noted(ctx, thread, || Ok(None)),
    }
}

pub(crate) fn thread_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    place: String,
) -> Result<Option<ThreadRow>, Error> {
    match PLACES.get(ctx, &(agent, place))? {
        Some(id) => THREADS.get(ctx, &id),
        None => Ok(None),
    }
}

pub(crate) fn withheld(ctx: &QueryCtx, thread: u64) -> Result<Vec<WithheldFrame>, Error> {
    Ok(withheld_frames(ctx, thread, &PageRequest::every())?.items)
}

pub(crate) fn withheld_frames(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageRows<WithheldFrame>, Error> {
    let left_out = WITHHELD.range_of(ctx, &thread, page)?;
    let left_out = left_out.try_map(|key| {
        let frame = FRAMES.get(ctx, &key)?.ok_or_else(|| {
            corrupt(
                "withheld",
                &WITHHELD.key(&key),
                "names a frame that is gone",
            )
        })?;
        Ok(WithheldFrame {
            seq: key.1,
            size: frame.body.size(),
        })
    })?;
    Ok(left_out.into())
}

pub(crate) fn held(ctx: &QueryCtx, thread: u64) -> Result<Vec<Body>, Error> {
    Ok(held_inputs(ctx, thread, &PageRequest::every())?.items)
}

pub(crate) fn held_inputs(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageRows<Body>, Error> {
    let held = HELD.range_of(ctx, &thread, page)?;
    Ok(held.map(|(_, body)| body).into())
}

pub(crate) fn bound_places(
    ctx: &QueryCtx,
    conversation: u64,
    page: &PageRequest,
) -> Result<Option<BoundPlaces>, Error> {
    let Some(row) = THREADS.get(ctx, &conversation)? else {
        return Ok(None);
    };
    let opened = crate::conversations::binding(ctx, &row)?;
    let added = ALSO
        .range_of(ctx, &conversation, page)?
        .map(|(_, place)| place);
    Ok(Some(BoundPlaces { opened, added }))
}
