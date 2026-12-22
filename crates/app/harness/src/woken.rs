//! A wake's end, heard: wake tells an agent a wake is over as a `Result` on `wake/<id>`, and answers
//! whom it was armed for. One that backs a wait ends that wait (`waits::woken`); another reaches the
//! conversation its listener names, or the canonical one, and a closed one is told it was not delivered.
use ::program::{Error, ExecCtx, QueryCtx};
use identity_contract::AccountNumber;
use notifications_contract::{Change, Kind, Reason};

use crate::HarnessNotice;
use crate::agents::running;
use crate::bookings::note;
use crate::state::THREADS;
use crate::waits::Backed;

pub(crate) fn from_wake(ctx: &QueryCtx, change: &Change) -> Result<bool, Error> {
    Ok(
        ctx.same_program(&change.source.program, wake_contract::PROGRAM)?
            && change.source.object.kind() == wake_contract::KIND
            && change.reason == Reason::Result,
    )
}

fn own_listener(ctx: &QueryCtx, id: u64, agent: AccountNumber) -> Result<Option<u64>, Error> {
    let Some(listener) = crate::waits::marked(ctx, id)?.and_then(|marked| marked.listener) else {
        return Ok(None);
    };
    let row = THREADS.get(ctx, &listener)?;
    Ok(row.filter(|row| row.agent == agent).map(|row| row.id))
}

pub(crate) fn told(ctx: &ExecCtx, change: &Change) -> Result<Option<u64>, Error> {
    let Ok(id) = change.source.object.id().parse::<u64>() else {
        return Ok(None);
    };
    let heeded = change.kind == Kind::Added && running(ctx, change.recipient)?.is_some();
    if !heeded {
        return Ok(None);
    }
    if let Backed::Wait(told) = crate::waits::woken(ctx, id, change)? {
        return Ok(told);
    }
    let Some(ended) = crate::waits::wake_row(ctx, id)?.and_then(|woke| woke.ended) else {
        return Ok(None);
    };
    let listener = own_listener(ctx, id, change.recipient)?;
    let notice = HarnessNotice::WakeOver {
        wake: id,
        what: ended.text,
    };
    let told = note(ctx, change.recipient, listener, notice)?;
    if let Some(thread) = told {
        crate::resume::heard(ctx, thread)?;
    }
    Ok(told)
}
