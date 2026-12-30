//! Harness's own runs, each of which hears how it ended. One is booked with the scheduler, and what it
//! runs is a message harness sends itself (`begin`), so that a refusal after a wait is told
//! (`Op::Broke`) as one before it is (`Op::Unran`): what waited on the run ends with why.
use ::program::{
    AccountNumber, Cause, Ctx, EntryId, Error, ExecCtx, MessageId, Outcome, Reply, invalid,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub(crate) use harness_contract::OwnRun;
use scheduler_role::{RunRefused, Schedule as _, When};
use store::Map;

use crate::Op;
use crate::state::REPORTING;

/// The own runs under way, by the number of the message each began as.
pub(crate) const BEGUN: Map<u64, Begun> = Map::new("own-run/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Begun {
    run: OwnRun,
    pub(crate) entry: Option<EntryId>,
}

pub(crate) async fn book(ctx: &Ctx, when: When, run: OwnRun) -> Result<EntryId, Error> {
    let own = ctx.env().program.clone();
    let op = run.op();
    ctx.schedule_told(when, own, &op, told(run)).await
}

/// Booked as `account`, whose turn the run then takes where a block has no room for all that is due: so
/// what one agent booked makes neither another's runs nor harness's own wait.
pub(crate) async fn book_for(
    ctx: &Ctx,
    account: AccountNumber,
    when: When,
    run: OwnRun,
) -> Result<EntryId, Error> {
    let env = ctx.env();
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    let booked = scheduler_role::Op::Book {
        when,
        target: env.program.clone(),
        payload: abi::encode(&run.op()),
        told: Some(told(run)),
    };
    let entry: Option<EntryId> = ctx.call_as(account, scheduler, &booked).await?;
    entry.ok_or_else(|| invalid("a run in turn has no entry to answer"))
}

fn told(run: OwnRun) -> Vec<u8> {
    RunRefused::told_as(|refused| Op::Unran { run, refused })
}

pub(crate) async fn book_here(ctx: &Ctx, run: OwnRun) -> Result<EntryId, Error> {
    book(ctx, When::ThisBlock, run).await
}

pub(crate) async fn book_next(ctx: &Ctx, run: OwnRun) -> Result<EntryId, Error> {
    let next = ctx.env().height.saturating_add(1);
    book(ctx, When::Height(next), run).await
}

/// Goes on in a run of its own from where nothing can be waited for.
pub(crate) fn follow(ctx: &ExecCtx, run: OwnRun) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        begin(ctx, run, None);
        return;
    };
    let booked = scheduler_role::Op::Book {
        when: When::Height(env.height.saturating_add(1)),
        target: env.program.clone(),
        payload: abi::encode(&run.op()),
        told: Some(told(run)),
    };
    ctx.emit(scheduler.clone(), &booked, Reply::Wanted);
}

/// Runs it as this block ends, on fuel of its own, or in this run on a network without a scheduler.
pub(crate) async fn apart(ctx: &Ctx, run: OwnRun) {
    let booked = book_here(ctx, run.clone()).await;
    if booked.is_err() {
        begin(ctx, run, None);
    }
}

/// Goes on with a conversation as this block ends, on fuel of its own.
pub(crate) async fn go_on(ctx: &Ctx, thread: u64) {
    let wake = OwnRun::Wake { thread };
    let nobody_books = ctx.env().role(abi::role::SCHEDULER).is_err();
    if nobody_books {
        return begin(ctx, wake, None);
    }
    if book_here(ctx, wake).await.is_err() {
        crate::unbooked::WAKES.insert(ctx, &thread);
    }
}

pub(crate) fn begin(ctx: &ExecCtx, run: OwnRun, entry: Option<EntryId>) {
    let message = ctx.emit(&ctx.env().program, &run.op(), Reply::Wanted);
    BEGUN.put(ctx, &message.seq, &Begun { run, entry });
}

/// Whether this is the entry the scheduler ran, which began the run it stands for.
pub(crate) fn has_begun(ctx: &ExecCtx, op: &Op) -> bool {
    let env = ctx.env();
    let Cause::Scheduled { entry } = env.cause else {
        return false;
    };
    let by_harness = ctx.sent_by(&env.program).is_ok();
    let Some(run) = OwnRun::of(op).filter(|_| by_harness) else {
        return false;
    };
    begin(ctx, run, Some(entry));
    true
}

/// The number of the own run this is, and what it runs.
pub(crate) fn this(ctx: &ExecCtx) -> Result<Option<(u64, Begun)>, Error> {
    let env = ctx.env();
    let Cause::Message(message) = &env.cause else {
        return Ok(None);
    };
    if message.program != env.program {
        return Ok(None);
    }
    let begun = BEGUN.get(ctx, &message.seq)?;
    Ok(begun.map(|begun| (message.seq, begun)))
}

pub(crate) fn is_one(ctx: &ExecCtx) -> bool {
    matches!(this(ctx), Ok(Some(_)))
}

/// Hears how a message harness sent itself or another ended.
pub(crate) fn ended(ctx: &ExecCtx, message: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let began = message.seq;
    let refused = match outcome {
        Outcome::Applied { .. } => None,
        Outcome::Rejected(refused) => Some(refused),
    };
    let Some(refused) = refused else {
        BEGUN.remove(ctx, &began);
        return Ok(());
    };
    if !BEGUN.has(ctx, &began) {
        return Err(refused.clone());
    }
    // new code wakes what it cut off (`cut_off.rs`)
    if is_cut_off(refused) {
        BEGUN.remove(ctx, &began);
        return Ok(());
    }
    let why = crate::calls::refusal(refused);
    let broke = Op::Broke { began, why };
    ctx.emit(&ctx.env().program, &broke, Reply::None);
    Ok(())
}

fn is_cut_off(refused: &Error) -> bool {
    let cancelled = abi::kernel::awaits::cancelled("");
    let same_reason = refused.code == cancelled.reason;
    same_reason && refused.message.ends_with(&cancelled.sentence)
}

pub(crate) async fn broke(ctx: &Ctx, began: u64, why: String) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(Begun { run, entry }) = BEGUN.get(ctx, &began)? else {
        return Ok(());
    };
    BEGUN.remove(ctx, &began);
    over(ctx, run, Some(began), entry, why).await
}

pub(crate) async fn refused(ctx: &Ctx, run: OwnRun, refused: RunRefused) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    let entry = refused.entry;
    let why = crate::calls::refusal(&::program::kernel::error_from(refused.refusal));
    over(ctx, run, None, Some(entry), why).await
}

async fn over(
    ctx: &Ctx,
    run: OwnRun,
    began: Option<u64>,
    entry: Option<EntryId>,
    why: String,
) -> Result<(), Error> {
    match run {
        OwnRun::Call { thread, call, made } => {
            crate::calls::unran(ctx, thread, call, made, why).await
        }
        OwnRun::Watch { watch } => crate::watches::unran(ctx, watch, why).await,
        OwnRun::Wake { thread } => crate::resume::unwoken(ctx, thread, began, why).await,
        OwnRun::Report { manager } => {
            REPORTING.remove(ctx, &manager);
            Ok(())
        }
        OwnRun::Booked => match entry {
            Some(entry) => crate::bookings::refused(ctx, entry, why).await,
            None => Ok(()),
        },
        OwnRun::PickUp { since } => crate::cut_off::refused(ctx, since, why).await,
        OwnRun::Unanswered { thread, owed } => {
            crate::owed::let_go_untold(ctx, thread, owed, &why).await
        }
        OwnRun::ListProgram { program, code } => {
            crate::network_list::unread(ctx, program, code, &why)
        }
        OwnRun::Refused {
            thread,
            owed,
            no_answer_comes,
        } => crate::refusals::untold(ctx, thread, owed, no_answer_comes),
        OwnRun::OwedBelow { thread, .. } => crate::owed::unread(ctx, thread, &why).await,
        OwnRun::AnswersOver => crate::owed::let_go_unannounced(ctx),
        // what waits on the provider asks at its own time, and what an agent has not heard is said to
        // it with the next thing it hears
        OwnRun::AskSooner { .. } | OwnRun::Unheard { .. } => Ok(()),
    }
}

pub(crate) async fn run(ctx: &Ctx, run: OwnRun) -> Result<(), Error> {
    if !is_one(ctx) {
        return Err(::program::unauthorized(
            "harness's own runs are sent by harness alone",
        ));
    }
    match run {
        OwnRun::OwedBelow { thread, below } => {
            crate::owed::looked_through(ctx, thread, Some(below)).await
        }
        OwnRun::Unanswered { thread, owed } => crate::owed::ends(ctx, thread, owed).await,
        OwnRun::AnswersOver => crate::owed::announce_ended(ctx),
        OwnRun::Unheard { agent } => crate::owed::deliver(ctx, agent),
        OwnRun::Refused {
            thread,
            owed,
            no_answer_comes,
        } => crate::refusals::tell_the_rest(ctx, thread, owed, no_answer_comes).await,
        OwnRun::AskSooner { provider, after } => {
            crate::resume::ask_sooner(ctx, &provider, Some(after)).await
        }
        OwnRun::ListProgram { program, code } => crate::network_list::read(ctx, program, code),
        OwnRun::Call { .. }
        | OwnRun::Watch { .. }
        | OwnRun::Wake { .. }
        | OwnRun::Report { .. }
        | OwnRun::Booked
        | OwnRun::PickUp { .. } => Err(invalid("this run is sent as the op of its own it has")),
    }
}
