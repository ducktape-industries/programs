//! A conversation as its turn, or a call of it, ends: whether anything is left to move it
//! (`rest_of`), and what harness then asks it once more before it lets it be. First the answers it
//! owes (owed.rs), then, once what the turn posted was heard (`Op::Rested`), the work it was given
//! (given.rs) and room for more work (at_work.rs). One of them is asked at a time, since what it is
//! asked with is its next input and it rests no more. Nothing asks it whether it did all that its
//! posts told of: models asked so came back to people over nothing, and each short answer cost a turn.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Reply};

use crate::agents::thread;
use crate::state::THREADS;
use crate::{Asking, HarnessNotice, Op, ThreadRow, Wake, wakes};

pub(crate) enum Rest {
    WorkGoesOn,
    // a run it booked wakes it later, which tells nobody anything now
    OnlyBooked,
    Over,
}

/// Whether nothing of a conversation goes on but streams, those a gather of its waits for among them.
pub(crate) fn rests(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    let nothing_to_hear = row.asking == Asking::Idle && !row.due() && row.held == 0;
    Ok(nothing_to_hear && crate::gather::no_call_runs(ctx, row)?)
}

pub(crate) fn rest_of(ctx: &QueryCtx, row: &ThreadRow) -> Result<Rest, Error> {
    let idle = rests(ctx, row)?;
    let here = idle && !row.closed && !crate::external::is_external(ctx, row.id);
    if !here || crate::failures::unresolved(ctx, row)? {
        return Ok(Rest::WorkGoesOn);
    }
    let going_on = !wakes::going_on(ctx, row)?.is_empty();
    if going_on || some(wakes::handed(ctx, row)?)? {
        return Ok(Rest::WorkGoesOn);
    }
    Ok(match some(wakes::booked(ctx, row)?)? {
        true => Rest::OnlyBooked,
        false => Rest::Over,
    })
}

fn some(mut wakes: impl Iterator<Item = Result<Wake, Error>>) -> Result<bool, Error> {
    Ok(wakes.next().transpose()?.is_some())
}

pub(crate) async fn rest(ctx: &Ctx, id: u64) -> Result<(), Error> {
    crate::conversations::retire(ctx, id)?;
    let is_talk = crate::talks::is_talk(ctx, id);
    if !is_talk {
        crate::idle_compaction::arm(ctx, id).await?;
    }
    let Some(row) = THREADS.get(ctx, &id)? else {
        return Ok(());
    };
    crate::talks::rested(ctx, &row)?;
    crate::public_activity::settled(ctx, &row)?;
    crate::owed::rested(ctx, id).await?;
    let worth_hearing =
        crate::given::carries_untold(ctx, id)? || crate::at_work::may_have_room(ctx, &row)?;
    if worth_hearing {
        let rested = Op::Rested { thread: id };
        ctx.emit(&ctx.env().program, &rested, Reply::None);
        return Ok(());
    }
    asked_nothing_more(ctx, id)
}

/// Nothing is left to ask it once more. Where no work of its goes on either, its words are no more needed
/// where they were told.
fn asked_nothing_more(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    match rest_of(ctx, &row)? {
        Rest::WorkGoesOn => Ok(()),
        Rest::OnlyBooked | Rest::Over => crate::talks::lets_go(ctx, &row),
    }
}

pub(crate) fn rested(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    crate::given::rested(ctx, id)?;
    asked_nothing_more(ctx, id)?;
    match crate::at_work::may_have_room(ctx, &thread(ctx, id)?)? {
        true => crate::unheard::hear(ctx, crate::unheard::Unheard::Rest { thread: id }),
        false => Ok(()),
    }
}

// what comes along with a message for the model to know, and gives it no turn of its own
pub(crate) fn asks_nothing(notice: &HarnessNotice) -> bool {
    tells_what_it_runs_on(notice)
        || matches!(
            notice,
            HarnessNotice::WrittenDown { .. }
                | HarnessNotice::SaidByAnother { .. }
                | HarnessNotice::HandedOn { .. }
        )
}

/// A room's rules, the network's context, the system prompt and the tools, each told once: the rest
/// of the conversation is read with them.
pub(crate) fn tells_what_it_runs_on(notice: &HarnessNotice) -> bool {
    matches!(
        notice,
        HarnessNotice::Rules { .. }
            | HarnessNotice::Context { .. }
            | HarnessNotice::ContextChanged { .. }
            | HarnessNotice::SystemChanged { .. }
            | HarnessNotice::SystemRestored
            | HarnessNotice::ToolsChanged { .. }
    )
}
