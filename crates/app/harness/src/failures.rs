//! A conversation's failed model asks (`FINAL_ERRORS`, by agent and thread) and their pickup: `Retry`
//! or a person's `Resume` asks the input a step gave up on again, or compacts again after a failed idle
//! compaction; an answered turn, a summary after a compaction that gave up, or a close clears them.
//! What the model refused is never asked again, so it is reported and leaves nothing to pick up, and nor does
//! what went on to another agent (`left_to_listeners.rs`).
use ::program::{Error, ExecCtx, QueryCtx, Range};
use identity_role::AccountNumber;
use store::{PageRequest, PageResponse};

use crate::state::{COMPACTION_GAVE_UP, FINAL_ERRORS, FRAMES, MODEL_FAILURES, RETRY_SINCE};
use crate::talks::without_sealed;
use crate::turns::append;
use crate::{Asking, Body, FinalError, ThreadRow};

enum Next {
    HeldByItsProvider,
    KeepsAsking,
    Stopped,
}

pub(crate) fn failed(ctx: &ExecCtx, thread: &ThreadRow, text: String) -> Result<(), Error> {
    recorded(ctx, thread, text, Next::KeepsAsking)
}

pub(crate) fn gave_up(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    compacting: bool,
    text: String,
) -> Result<(), Error> {
    if thread.closed {
        return Ok(());
    }
    if crate::refusals::gave_up(&text) {
        return refused(ctx, thread, &text);
    }
    if compacting {
        COMPACTION_GAVE_UP.insert(ctx, &thread.id);
    }
    recorded(ctx, thread, text, Next::Stopped)
}

fn refused(ctx: &ExecCtx, thread: &ThreadRow, text: &str) -> Result<(), Error> {
    crate::usage::model_failed(ctx, thread, text)?;
    cleared(ctx, thread)?;
    let line = format!(
        "thread {} ({}, agent {}): {text}; harness never sends the model again what it refused, so there is nothing to retry",
        thread.id, thread.title, thread.agent
    );
    crate::resume::queue_failure_report(ctx, thread, line)?;
    Ok(())
}

fn recorded(ctx: &ExecCtx, thread: &ThreadRow, text: String, next: Next) -> Result<(), Error> {
    if thread.closed {
        return Ok(());
    }
    let first = RETRY_SINCE.get(ctx, &thread.id)?;
    if first.is_some() {
        RETRY_SINCE.remove(ctx, &thread.id);
    }
    crate::usage::model_failed(ctx, thread, &without_sealed(&text))?;
    put(ctx, thread, text, first, 1, next)
}

pub(crate) fn held(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    provider: &str,
    why: &str,
) -> Result<(), Error> {
    if FINAL_ERRORS.has(ctx, &(thread.agent, thread.id)) {
        return Ok(());
    }
    let provider = crate::model_program::called(ctx, provider);
    let text = format!("{provider} gives no answer now, so the message waits there: {why}");
    append(ctx, thread, Body::Notice { text: text.clone() })?;
    recorded(ctx, thread, text, Next::HeldByItsProvider)
}

pub(crate) fn retrying(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    text: String,
    attempt: u32,
    named: bool,
) -> Result<(), Error> {
    if thread.closed {
        return Ok(());
    }
    crate::usage::model_retried(ctx, thread, &without_sealed(&text))?;
    let first = match RETRY_SINCE.get(ctx, &thread.id)? {
        Some(first) => first,
        None => {
            let height = ctx.env().height;
            RETRY_SINCE.put(ctx, &thread.id, &height);
            height
        }
    };
    let listed = FINAL_ERRORS.get(ctx, &(thread.agent, thread.id))?.is_some();
    let shown = named || listed;
    if !shown {
        return Ok(());
    }
    let next = Next::KeepsAsking;
    put(ctx, thread, text, Some(first), u64::from(attempt), next)
}

/// One more failure of a conversation that is listed: the list says why it fails now, since what it said
/// before may be mended.
pub(crate) fn still_failing(ctx: &ExecCtx, thread: &ThreadRow, text: String) -> Result<(), Error> {
    crate::usage::model_retried(ctx, thread, &without_sealed(&text))?;
    let key = (thread.agent, thread.id);
    let Some(told) = FINAL_ERRORS.get(ctx, &key)? else {
        return Ok(());
    };
    let env = ctx.env();
    let error = FinalError {
        text,
        height: env.height,
        time: env.time,
        count: told.count.saturating_add(1),
        ..told
    };
    FINAL_ERRORS.put(ctx, &key, &error);
    Ok(())
}

fn put(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    text: String,
    first: Option<u64>,
    count: u64,
    next: Next,
) -> Result<(), Error> {
    let key = (thread.agent, thread.id);
    let env = ctx.env();
    let run = FINAL_ERRORS.get(ctx, &key)?;
    let began = first.unwrap_or(env.height);
    let error = FinalError {
        thread: thread.id,
        text,
        frame: thread.frames,
        height: env.height,
        time: env.time,
        since: run.as_ref().map_or(began, |run| run.since),
        count: run.map_or(count, |run| run.count.saturating_add(1)),
    };
    FINAL_ERRORS.put(ctx, &key, &error);
    let then = match next {
        Next::HeldByItsProvider => "the turn goes on by itself once it answers again".to_owned(),
        Next::KeepsAsking => format!(
            "harness keeps asking by itself, and Retry {{ thread: {} }} asks at once",
            thread.id
        ),
        Next::Stopped => format!(
            "harness asks nothing more until new input comes, and Retry {{ thread: {} }} asks again at once",
            thread.id
        ),
    };
    let line = format!(
        "thread {} ({}, agent {}): {}; inspect FinalErrors; {then}",
        thread.id,
        thread.title,
        thread.agent,
        without_sealed(&error.text)
    );
    crate::resume::queue_failure_report(ctx, thread, line)?;
    Ok(())
}

pub(crate) fn unresolved(ctx: &QueryCtx, thread: &ThreadRow) -> Result<bool, Error> {
    let listed = FINAL_ERRORS.get(ctx, &(thread.agent, thread.id))?.is_some();
    let retrying = MODEL_FAILURES.get(ctx, &thread.id)?.is_some();
    Ok(listed || retrying)
}

pub(crate) fn picked_up(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let idle = !thread.closed && thread.asking == Asking::Idle;
    let stopped = idle && !thread.due();
    if !stopped {
        return Ok(());
    }
    let compaction = COMPACTION_GAVE_UP.has(ctx, &thread.id);
    if !is_settled(ctx, thread)? {
        COMPACTION_GAVE_UP.remove(ctx, &thread.id);
        thread.seen = thread.last_input - 1;
        let by = crate::agents::sender_words(ctx);
        let text = format!("re-asked by {by} after a turn that gave up");
        return append(ctx, thread, Body::Notice { text });
    }
    if compaction {
        crate::idle_compaction::again(ctx, thread.id);
        return Ok(());
    }
    cleared(ctx, thread)
}

/// Whether its last input leaves nothing to ask: it was answered, the model refused it for good, or all of it
/// went on to another agent.
fn is_settled(ctx: &ExecCtx, thread: &ThreadRow) -> Result<bool, Error> {
    let its_last_turn_stands = thread.last_stop.is_some();
    let nothing_to_answer = thread.last_input == 0 || its_last_turn_stands;
    if nothing_to_answer {
        return Ok(true);
    }
    came_since_its_last_input(ctx, thread, |body| {
        let was_answered = matches!(body, Body::Turn { .. });
        let went_on = crate::left_to_listeners::leaves_nothing(body);
        was_answered || went_on || crate::refusals::is_given_up(body)
    })
}

/// Whether the model refused its last input for good.
pub(crate) fn is_refused(ctx: &QueryCtx, thread: &ThreadRow) -> Result<bool, Error> {
    if thread.last_stop.is_some() {
        return Ok(false);
    }
    came_since_its_last_input(ctx, thread, crate::refusals::is_given_up)
}

fn came_since_its_last_input(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    is_such: impl Fn(&Body) -> bool,
) -> Result<bool, Error> {
    let since = Range::new(
        FRAMES.key(&(thread.id, thread.last_input)),
        FRAMES.prefix_of(&thread.id).end,
    );
    for read in FRAMES.walk(ctx, since)?.frames() {
        if is_such(&read?.body) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn compaction_over(ctx: &ExecCtx, thread: &ThreadRow) -> Result<(), Error> {
    let gave_up = COMPACTION_GAVE_UP.has(ctx, &thread.id);
    let asked_while_idle = crate::idle_compaction::due(ctx, thread.id);
    let was_the_failed_ask = gave_up || asked_while_idle;
    if !was_the_failed_ask {
        return Ok(());
    }
    MODEL_FAILURES.remove(ctx, &thread.id);
    COMPACTION_GAVE_UP.remove(ctx, &thread.id);
    let key = (thread.agent, thread.id);
    if FINAL_ERRORS.get(ctx, &key)?.is_some() {
        FINAL_ERRORS.remove(ctx, &key);
    }
    if RETRY_SINCE.get(ctx, &thread.id)?.is_some() {
        RETRY_SINCE.remove(ctx, &thread.id);
    }
    Ok(())
}

pub(crate) fn cleared(ctx: &ExecCtx, thread: &ThreadRow) -> Result<(), Error> {
    let key = (thread.agent, thread.id);
    MODEL_FAILURES.remove(ctx, &thread.id);
    COMPACTION_GAVE_UP.remove(ctx, &thread.id);
    crate::refusals::cleared(ctx, thread.id);
    if FINAL_ERRORS.get(ctx, &key)?.is_some() {
        FINAL_ERRORS.remove(ctx, &key);
    }
    if RETRY_SINCE.get(ctx, &thread.id)?.is_some() {
        RETRY_SINCE.remove(ctx, &thread.id);
    }
    Ok(())
}

pub(crate) fn of_agent(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<FinalError>, Error> {
    Ok(FINAL_ERRORS
        .range_of(ctx, &agent, page)?
        .map(|(_, error)| told(error)))
}

/// An error as harness answers it to whoever asks, who holds no key to what a talk's holds sealed.
pub(crate) fn told(error: FinalError) -> FinalError {
    FinalError {
        text: without_sealed(&error.text),
        ..error
    }
}

pub(crate) fn of_thread(ctx: &QueryCtx, id: u64) -> Result<Option<FinalError>, Error> {
    Ok(kept(ctx, id)?.map(told))
}

pub(crate) fn kept(ctx: &QueryCtx, id: u64) -> Result<Option<FinalError>, Error> {
    let Some(one) = crate::threads::lasting(ctx, id)? else {
        return Ok(None);
    };
    FINAL_ERRORS.get(ctx, &(one.agent, id))
}

pub(crate) fn every(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<FinalError>, Error> {
    Ok(FINAL_ERRORS.range(ctx, page)?.map(|(_, error)| told(error)))
}
