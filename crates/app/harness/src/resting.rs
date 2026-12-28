//! A conversation as its turn, or a call of it, ends: whether anything is left to move it
//! (`rest_of`), and what harness then asks it once more before it lets it be. First the answers it
//! owes (owed.rs), then, once what the turn posted was heard (`Op::Rested`), the work it was given
//! (given.rs), what a turn that did nothing but post may have left undone (`only_posted`, here), and
//! room for more work (at_work.rs). One of them is asked at a time, since what it is asked with is
//! its next input and it rests no more.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Reply};

use crate::agents::thread;
use crate::state::{FRAMES, THREADS};
use crate::{Body, HarnessNotice, HeardInput, Op, Said, ThreadRow, Via, Wake, wakes};

pub(crate) enum Rest {
    WorkGoesOn,
    // a run it booked wakes it later, which tells nobody anything now
    OnlyBooked,
    Over,
}

pub(crate) fn rest_of(ctx: &QueryCtx, row: &ThreadRow) -> Result<Rest, Error> {
    let idle = row.rests();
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
    crate::idle_compaction::arm(ctx, id).await?;
    let Some(row) = THREADS.get(ctx, &id)? else {
        return Ok(());
    };
    crate::public_activity::settled(ctx, &row)?;
    crate::owed::rested(ctx, id).await?;
    let worth_hearing = crate::given::carries_untold(ctx, id)?
        || only_posted(ctx, id)?
        || crate::at_work::may_have_room(ctx, &row)?;
    if worth_hearing {
        let rested = Op::Rested { thread: id };
        ctx.emit(&ctx.env().program, &rested, Reply::None);
    }
    Ok(())
}

pub(crate) async fn rested(ctx: &Ctx, id: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    crate::given::rested(ctx, id)?;
    ask_what_is_left(ctx, id)?;
    crate::unheard::hear(ctx, crate::unheard::Unheard::Rest { thread: id }).await
}

fn ask_what_is_left(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if !only_posted(ctx, id)? {
        return Ok(());
    }
    let mut row = thread(ctx, id)?;
    match rest_of(ctx, &row)? {
        Rest::Over => crate::turns::wake_with(ctx, &mut row, HarnessNotice::OnlyPosted),
        Rest::OnlyBooked | Rest::WorkGoesOn => Ok(()),
    }
}

// Whether all it did since a person's message gave it the turn was to post, the answer to that
// message among it. A model often says that it takes something on and stops, and nothing is done.
// Any notice that asks something of it, the one this leads to included, stands between, so no
// message is asked about twice.
fn only_posted(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let row = thread(ctx, id)?;
    if row.closed || !row.rests() {
        return Ok(false);
    }
    let mut back = FRAMES.back_from(id, row.frames);
    let mut posted = false;
    let mut in_this_turn = true;
    while let Some(frame) = back.next(ctx)? {
        match frame.body {
            Body::Turn { said, .. } if in_this_turn && nothing_but_posts(&said) => {
                posted |= said.iter().any(|said| called(said).is_some());
            }
            Body::Refused { tool, .. }
            | Body::Result { tool, .. }
            | Body::Receipt { tool, .. }
            | Body::Arrived { tool, .. }
            | Body::Read { tool, .. }
                if crate::post_input::posts(&tool) => {}
            Body::Heard { items } => {
                if a_person_was_answered(ctx, &items)? {
                    return Ok(posted);
                }
                in_this_turn = false;
            }
            Body::Harness { notice } if asks_nothing(&notice) => {}
            Body::Notice { .. } => {}
            _ => return Ok(false),
        }
    }
    Ok(false)
}

fn nothing_but_posts(said: &[Said]) -> bool {
    said.iter().filter_map(called).all(crate::post_input::posts)
}

fn called(said: &Said) -> Option<&str> {
    match said {
        Said::ToolUse { name, .. } | Said::ServerToolUse { name, .. } => Some(name),
        Said::Text(_)
        | Said::Thinking { .. }
        | Said::RedactedThinking(_)
        | Said::ServerToolResult(_)
        | Said::Cited { .. } => None,
    }
}

fn a_person_was_answered(ctx: &QueryCtx, items: &[HeardInput]) -> Result<bool, Error> {
    for item in items {
        let Via::Owed { owed, .. } = item.via else {
            continue;
        };
        let Some(author) = item.envelope.author.account() else {
            continue;
        };
        let answered = !crate::owed::RECORDS.has(ctx, &owed);
        if answered && crate::posted::is_person(ctx, author)? {
            return Ok(true);
        }
    }
    Ok(false)
}

// what comes along with a message for the model to know, and gives it no turn of its own
pub(crate) fn asks_nothing(notice: &HarnessNotice) -> bool {
    tells_what_it_runs_on(notice) || matches!(notice, HarnessNotice::WrittenDown { .. })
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
