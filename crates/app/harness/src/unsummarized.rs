//! The frames of a conversation no summary could be made of: its context leaves them out and goes
//! on from a note that stands in their place, and its transcript keeps them whole.
use ::program::{Error, ExecCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::turns::append;
use crate::{Body, ThreadRow, Wire, wire};

/// The first frame the note at `note` stands for, and the last summary that landed before it.
#[derive(Clone, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize, BorshSchema)]
pub(crate) struct LeftOut {
    note: u64,
    from: u64,
    summary_before: Option<u64>,
}

pub(crate) const LEFT_OUT: Map<u64, LeftOut> = Map::new("unsummarized/");

pub(crate) fn leave_out(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    through: u64,
    why: String,
) -> Result<(), Error> {
    if thread.closed {
        return Ok(());
    }
    let standing = LEFT_OUT.get(ctx, &thread.id)?;
    let note_it_goes_on_from = standing.filter(|left| Some(left.note) == thread.summary);
    let (from, summary_before) = match note_it_goes_on_from {
        Some(left) => (left.from, left.summary_before),
        None => (thread.base, thread.summary),
    };
    let before = match summary_before {
        Some(seq) => Some(crate::turns::summary_words(ctx, thread.id, seq)?),
        None => None,
    };
    let said = format!(
        "frames {from} to {through} of this conversation could not be summarized ({why}): they are left out of its context, a note stands in their place, and it goes on"
    );
    crate::usage::model_failed(ctx, thread, &said)?;
    append(ctx, thread, Body::Notice { text: said.clone() })?;
    let note = note(before, from, through);
    let block = wire::harness::unsealed_summary(note);
    let wire = Wire::Harness;
    append(ctx, thread, Body::Compaction { wire, block })?;
    let left = LeftOut {
        note: thread.frames,
        from,
        summary_before,
    };
    LEFT_OUT.put(ctx, &thread.id, &left);
    crate::turns::goes_on_from(ctx, thread, through, 0)?;
    crate::talks::tells_notes_anew(ctx, thread.id)?;
    let line = format!(
        "thread {} ({}, agent {}): {said}; read them with FramesFrom",
        thread.id, thread.title, thread.agent
    );
    let manager_is_to_hear = crate::resume::queue_failure_report(ctx, thread, line)?;
    if manager_is_to_hear {
        crate::unbooked::REPORTS.insert(ctx, &thread.manager);
    }
    Ok(())
}

fn note(summary_before: Option<String>, from: u64, through: u64) -> String {
    let left_out = format!(
        "[From harness: frames {from} to {through} of this conversation are left out here, because no summary of them could be made. What was said and done in them is not in your context. Find it with thread_search and thread_read before you rely on it or say it did not happen.]"
    );
    match summary_before {
        Some(summary) => format!("{summary}\n\n{left_out}"),
        None => left_out,
    }
}

pub(crate) fn closed(ctx: &ExecCtx, id: u64) {
    LEFT_OUT.remove(ctx, &id);
}
