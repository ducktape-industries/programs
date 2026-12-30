//! What harness waits on for an agent, and how it is let go. Each ask answered whole is named by the
//! tool call, the command under it or the booked run that sent it, so the program holding it
//! withdraws it by that name; an answer nothing outside the network holds is waited on no more.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub(crate) use harness_contract::{Waited, Waiter};

use ::program::implements::Called;
use ::program::within::Sealed;
use ::program::{Ctx, Error, ExecCtx, ProgramId, QueryCtx, code, corrupt, not_found};
use identity_role::AccountNumber;
use pending_trait::Delivery;
use store::Map;
use workspace_trait::AsAgent;

use crate::agents::{sender_words, thread};

use crate::gate::Act;
use crate::state::{AWAITED, BOOKINGS, THREADS, WATCHES};

pub(crate) const OWN: u64 = 0;

pub(crate) const CALL_ASKS: Map<(u64, String, u64), ProgramId> = Map::new("call-asked-of/");
pub(crate) const RUN_ASKS: Map<u64, ProgramId> = Map::new("run-asked-of/");

pub(crate) fn asks(ctx: &ExecCtx, waiter: &Waiter, program: &ProgramId) {
    match waiter {
        Waiter::Call { thread, call, at } => {
            CALL_ASKS.put(ctx, &(*thread, call.clone(), *at), program);
        }
        Waiter::Run { entry } => RUN_ASKS.put(ctx, entry, program),
    }
}

pub(crate) fn asks_no_more(ctx: &ExecCtx, waiter: &Waiter) {
    match waiter {
        Waiter::Call { thread, call, at } => {
            let key = (*thread, call.clone(), *at);
            CALL_ASKS.remove(ctx, &key);
            CALLS_HELD.remove(ctx, &key);
        }
        Waiter::Run { entry } => {
            RUN_ASKS.remove(ctx, entry);
            RUNS_HELD.remove(ctx, entry);
        }
    }
}

pub(crate) fn drawing(thread: u64, call: &str) -> Delivery {
    let name = Waiter::call(thread, call, OWN).name();
    Delivery::Named { name }
}

/// What a command `program` runs is given to act as its agent by: a command acts so only where the
/// program in the role runs it, the one harness hears one from, and only under a tool call, so one of
/// a booked run acts as nobody.
fn acts_as(ctx: &QueryCtx, program: &str, waiter: &Waiter) -> Result<Option<AsAgent>, Error> {
    let Waiter::Call { thread, call, .. } = waiter else {
        return Ok(None);
    };
    let runs_commands = workspace_trait::is_seated(ctx, program)?;
    Ok(runs_commands.then(|| crate::as_agent(*thread, call)))
}

pub(crate) fn named(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
    waiter: &Waiter,
) -> Result<Option<Sealed>, Error> {
    let name = waiter.name();
    if let Some(egress_trait::Op::Request(asked)) = Called::opened::<egress_trait::Op, _>(payload) {
        let delivery = Delivery::Named { name };
        let asked = egress_trait::Request { delivery, ..asked };
        return Ok(Some(Sealed::of::<egress_trait::Op>(
            &egress_trait::Op::Request(asked),
        )));
    }
    if let Some(workspace_trait::Op::Call(asked)) =
        Called::opened::<workspace_trait::Op, _>(payload)
    {
        let asked = workspace_trait::Call {
            delivery: Delivery::Named { name },
            as_agent: acts_as(ctx, target, waiter)?,
            ..asked
        };
        return Ok(Some(Sealed::of::<workspace_trait::Op>(
            &workspace_trait::Op::Call(asked),
        )));
    }
    let program = ctx.runs_as(target)?;
    let acting = match acts_as(ctx, &program, waiter)? {
        Some(as_agent) => workspace_trait::acting(ctx, payload, as_agent)?,
        None => None,
    };
    Ok(match acting {
        Some(op) => pending_trait::named(ctx, &program, name, &op),
        None => pending_trait::sent_on(ctx, &program, name, payload),
    })
}

/// The programs that hold an ask of the call, or of a command under it.
pub(crate) fn asked_of(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Vec<ProgramId>, Error> {
    let of_call = CALL_ASKS.prefix_of(&(thread, call.to_owned()));
    let asked = CALL_ASKS.scan(ctx, of_call)?.into_iter();
    Ok(asked.map(|(_, program)| program).collect())
}

async fn withdraw(ctx: &Ctx, program: ProgramId, name: Vec<u8>) -> Result<(), Error> {
    let withdrawal = pending_trait::withdrawal(Delivery::Named { name });
    match ctx.call_raw(program, withdrawal.bytes()).await {
        Err(error) if error.code != code::NOT_FOUND => Err(error),
        Ok(_) | Err(_) => Ok(()),
    }
}

pub(crate) async fn asks_of(ctx: &Ctx, thread: u64, call: &str) -> Result<bool, Error> {
    let of_call = CALL_ASKS.prefix_of(&(thread, call.to_owned()));
    let mut its_own = false;
    for ((_, _, at), program) in CALL_ASKS.scan(ctx, of_call)? {
        let waiter = Waiter::call(thread, call, at);
        withdraw(ctx, program, waiter.name()).await?;
        asks_no_more(ctx, &waiter);
        its_own |= at == OWN;
    }
    Ok(its_own)
}

pub(crate) fn may(ctx: &ExecCtx, agent: AccountNumber, thread: Option<u64>) -> Result<(), Error> {
    if crate::gate::sent_by_agent(ctx, agent) {
        return Ok(());
    }
    let row = match thread {
        Some(id) => THREADS.get(ctx, &id)?,
        None => None,
    };
    let opened_under = row.map(|row| row.manager);
    crate::gate::stewarded(ctx, agent, opened_under, Act::Run)
}

pub(crate) fn waits_in(
    ctx: &QueryCtx,
    of: &Waited,
) -> Result<Option<(AccountNumber, Option<u64>)>, Error> {
    Ok(match of {
        Waited::Stream { watch } => {
            let row = WATCHES.get(ctx, watch)?;
            row.map(|row| (row.agent, Some(row.thread)))
        }
        Waited::Call { thread, .. } => {
            let row = THREADS.get(ctx, thread)?;
            row.map(|row| (row.agent, Some(row.id)))
        }
        Waited::Run { entry } => {
            let booking = BOOKINGS.get(ctx, entry)?;
            booking.map(|booking| (booking.agent, booking.thread))
        }
    })
}

pub(crate) async fn let_go(ctx: &Ctx, of: Waited) -> Result<(), Error> {
    match of {
        Waited::Stream { watch } => crate::watches::let_go(ctx, watch).await,
        Waited::Call { thread, call } => call_let_go(ctx, thread, &call).await,
        Waited::Run { entry } => run_let_go(ctx, entry).await,
    }
}

async fn call_let_go(ctx: &Ctx, id: u64, call: &str) -> Result<(), Error> {
    let agent = thread(ctx, id)?.agent;
    may(ctx, agent, Some(id))?;
    match ended(ctx, id, call).await? {
        true => Ok(()),
        false => Err(not_found(format!(
            "call {call} of conversation {id} waits for no answer"
        ))),
    }
}

async fn ended(ctx: &Ctx, id: u64, call: &str) -> Result<bool, Error> {
    if let Some(waited) = crate::gather::waits_for(ctx, id, call)? {
        let mut any = false;
        for child in waited {
            any |= Box::pin(ended(ctx, id, &child)).await?;
        }
        return Ok(any);
    }
    if let Some(watch) = crate::watches::watch_of(ctx, id, call)? {
        crate::watches::let_go(ctx, watch).await?;
        return Ok(true);
    }
    let withdrawn = asks_of(ctx, id, call).await?;
    if withdrawn {
        return Ok(true);
    }
    let key = (id, call.to_owned());
    if !AWAITED.has(ctx, &key) {
        return Ok(false);
    }
    AWAITED.remove(ctx, &key);
    crate::under_way::unsent(ctx, &Waiter::call(id, call, OWN));
    let by = sender_words(ctx);
    let why = format!(
        "{by} let this call go by LetGo, so harness waits for its answer no more. What it sent may have run or may still run: check before sending it again"
    );
    crate::calls::closed(ctx, id, call, Err(why)).await?;
    crate::own_runs::go_on(ctx, id).await;
    Ok(true)
}

async fn run_let_go(ctx: &Ctx, entry: u64) -> Result<(), Error> {
    let booking = BOOKINGS
        .get(ctx, &entry)?
        .ok_or_else(|| not_found(format!("no booked run {entry}")))?;
    may(ctx, booking.agent, booking.thread)?;
    let Some(program) = RUN_ASKS.get(ctx, &entry)? else {
        return Err(not_found(format!(
            "booked run {entry} waits for no answer that can be withdrawn: Unbook cancels one that has not run yet"
        )));
    };
    let waiter = Waiter::Run { entry };
    withdraw(ctx, program, waiter.name()).await?;
    asks_no_more(ctx, &waiter);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Holder {
    Egress,
    Model,
    Rank,
    Workspace,
}

impl Holder {
    fn program(self, ctx: &QueryCtx) -> Result<ProgramId, Error> {
        Ok(match self {
            Holder::Egress => ctx.env().role(abi::role::EGRESS)?.clone(),
            Holder::Model => "ducktape-industries/model".to_owned(),
            Holder::Rank => "ducktape-industries/rank".to_owned(),
            Holder::Workspace => "ducktape-industries/workspace".to_owned(),
        })
    }
}

pub(crate) const CALLS_HELD: Map<(u64, String, u64), Holder> = Map::new("call-asks/");
pub(crate) const RUNS_HELD: Map<u64, Holder> = Map::new("run-asks/");
pub(crate) const HELD: &[&str] = &[CALLS_HELD.prefix(), RUNS_HELD.prefix()];

pub(crate) fn asked_of_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = moves::take(ctx, HELD, after, limit);
    for (table, row) in &page.rows {
        let holder: Holder = abi::decode(&row.value)
            .map_err(|_| corrupt(table, &row.key, "names no program that holds an ask"))?;
        let program = holder.program(ctx)?;
        if *table == CALLS_HELD.prefix() {
            CALL_ASKS.put(ctx, &CALLS_HELD.key_of(&row.key)?, &program);
        } else {
            RUN_ASKS.put(ctx, &RUNS_HELD.key_of(&row.key)?, &program);
        }
    }
    Ok(page.next)
}
