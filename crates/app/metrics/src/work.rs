//! What metrics does by itself: a round every five minutes, and from it one small piece of work a block,
//! each booking the next, so that metrics holds up no block however many figures there are. The scheduler
//! tells of a piece that was refused, and the work goes on past it.
use ::program::{Error, ExecCtx, Reply};
use scheduler_role::{Op as Scheduler, RunRefused, When};

use crate::shelf::{self, Shelf, slot_at, time_of};
use crate::state::ROUND;
use crate::{Op, Work, dashboards, figures, looked, moved, reading};

fn book(ctx: &ExecCtx, when: When, work: Work) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let told = RunRefused::told_as(|refused| Op::WorkRefused {
        work: work.clone(),
        refused,
    });
    let booked = Scheduler::Book {
        when,
        target: env.program.clone(),
        payload: abi::encode(&Op::Work { work }),
        told: Some(told),
    };
    ctx.emit(scheduler.clone(), &booked, Reply::Wanted);
}

pub(crate) fn go_on(ctx: &ExecCtx, work: Work) {
    let next = ctx.env().height.saturating_add(1);
    book(ctx, When::Height(next), work);
}

pub(crate) fn begin_a_round(ctx: &ExecCtx) -> Result<(), Error> {
    let now = slot_at(ctx.env().time);
    let last = ROUND.get(ctx)?;
    if last.is_some_and(|begun| begun >= now) {
        return Ok(());
    }
    let has_stood = last.is_some_and(|begun| begun + 1 < now);
    if has_stood {
        shelf::breaks_off(ctx, Shelf::Alike(""))?;
    }
    ROUND.put(ctx, &now);
    dashboards::brings_the_first(ctx)?;
    book(ctx, When::Time(time_of(now + 1)), Work::Round);
    go_on(ctx, Work::Unread { round: now });
    go_on(ctx, Work::Changes);
    moved::begin(ctx, now)
}

pub(crate) fn work(ctx: &ExecCtx, work: Work) -> Result<(), Error> {
    match work {
        Work::Round => begin_a_round(ctx),
        Work::Unread { round } => reading::unread(ctx, round),
        Work::Read { round, figure } => reading::read(ctx, round, &figure),
        Work::Changes => looked::changes(ctx),
        Work::Look { program } => looked::look(ctx, &program),
        Work::Compare => moved::compare(ctx),
        Work::Sweep { shelf } => {
            if shelf::sweep(ctx, shelf)? {
                go_on(ctx, Work::Sweep { shelf });
            }
            Ok(())
        }
        Work::SweepChanges { dashboard } => {
            if dashboards::sweep(ctx, dashboard)? {
                go_on(ctx, Work::SweepChanges { dashboard });
            }
            Ok(())
        }
    }
}

pub(crate) fn refused(ctx: &ExecCtx, work: Work, why: &str) -> Result<(), Error> {
    match work {
        Work::Round => {
            let next = slot_at(ctx.env().time) + 1;
            book(ctx, When::Time(time_of(next)), Work::Round);
            Ok(())
        }
        Work::Unread { round } => reading::begin(ctx, round),
        Work::Read { round, figure } => {
            figures::rest(ctx, &figure, why)?;
            reading::go_on_after(ctx, round, &figure)
        }
        Work::Look { program } => looked::go_on_after(ctx, &program),
        Work::Compare => moved::skip(ctx),
        Work::Changes | Work::Sweep { .. } | Work::SweepChanges { .. } => Ok(()),
    }
}
