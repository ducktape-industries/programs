//! The runs harness books: a tool call's, a stream's, a conversation's wake, a manager's report, the
//! one that sends an agent's booked op and the next page of what new code picks up. One refused whole (it trapped, or ran out of fuel) kept nothing, so the scheduler tells it
//! (`Op::Unran`), and what waited on it ends with why.
use ::program::{Ctx, EntryId, Error};
pub(crate) use harness_contract::OwnRun;

use scheduler_contract::{RunRefused, Schedule as _, When};

use crate::Op;
use crate::state::REPORTING;

pub(crate) async fn book(ctx: &Ctx, when: When, run: OwnRun) -> Result<EntryId, Error> {
    let op = run.op();
    let told = RunRefused::told_as(|refused| Op::Unran { run, refused });
    let own = ctx.env().program.clone();
    ctx.schedule_told(when, own, &op, told).await
}

pub(crate) async fn book_here(ctx: &Ctx, run: OwnRun) -> Result<EntryId, Error> {
    let as_this_block_ends = book(ctx, When::ThisBlock, run.clone()).await;
    match as_this_block_ends {
        Ok(entry) => Ok(entry),
        Err(_the_scheduler_is_older) => book_next(ctx, run).await,
    }
}

pub(crate) async fn book_next(ctx: &Ctx, run: OwnRun) -> Result<EntryId, Error> {
    let next = ctx.env().height.saturating_add(1);
    book(ctx, When::Height(next), run).await
}

pub(crate) async fn refused(ctx: &Ctx, run: OwnRun, refused: RunRefused) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    let entry = refused.entry;
    let why = crate::calls::refusal(&::program::kernel::error_from(refused.refusal));
    match run {
        OwnRun::Call { thread, call, made } => {
            crate::calls::unran(ctx, thread, call, made, why).await
        }
        OwnRun::Watch { watch } => crate::watches::unran(ctx, watch, why).await,
        OwnRun::Wake { thread } => crate::resume::unwoken(ctx, thread, why),
        OwnRun::Report { manager } => {
            REPORTING.remove(ctx, &manager);
            Ok(())
        }
        OwnRun::Booked => crate::bookings::refused(ctx, entry, why).await,
        OwnRun::PickUp { since } => crate::cut_off::refused(ctx, since, why).await,
    }
}
