//! What harness waits on for an agent, and how it is let go. Each ask answered whole is named by the
//! tool call, the command under it or the booked run that sent it, so the program holding it
//! withdraws it by that name; an answer nothing outside the network holds is waited on no more.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub(crate) use harness_contract::Waited;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, code, not_found};
use egress_contract as egress;
use identity_contract::AccountNumber;
use store::Map;

use crate::agents::{sender_words, thread};

use crate::gate::Act;
use crate::state::{AWAITED, BOOKINGS, THREADS, WATCHES};

use crate::turns::{bound, converse};

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Holder {
    Egress,
    Model,
    Rank,
    Workspace,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize)]
pub(crate) enum Waiter {
    Call { thread: u64, call: String, at: u64 },
    Run { entry: u64 },
}

pub(crate) const OWN: u64 = 0;

pub(crate) const CALL_ASKS: Map<(u64, String, u64), Holder> = Map::new("call-asks/");
pub(crate) const RUN_ASKS: Map<u64, Holder> = Map::new("run-asks/");

impl Waiter {
    pub fn call(thread: u64, call: &str, at: u64) -> Waiter {
        let call = call.to_owned();
        Waiter::Call { thread, call, at }
    }

    pub fn name(&self) -> Vec<u8> {
        abi::encode(self)
    }

    pub fn asks(&self, ctx: &ExecCtx, holder: Holder) {
        match self {
            Waiter::Call { thread, call, at } => {
                CALL_ASKS.put(ctx, &(*thread, call.clone(), *at), &holder);
            }
            Waiter::Run { entry } => RUN_ASKS.put(ctx, entry, &holder),
        }
    }

    pub fn asks_no_more(&self, ctx: &ExecCtx) {
        match self {
            Waiter::Call { thread, call, at } => {
                CALL_ASKS.remove(ctx, &(*thread, call.clone(), *at));
            }
            Waiter::Run { entry } => RUN_ASKS.remove(ctx, entry),
        }
    }
}

pub(crate) fn drawing(thread: u64, call: &str) -> model_contract::Delivery {
    let name = Waiter::call(thread, call, OWN).name();
    model_contract::Delivery::Named { name }
}

pub(crate) fn asked(ctx: &QueryCtx, target: &str) -> Result<Option<Holder>, Error> {
    let env = ctx.env();
    let egress = env.roles.get(abi::role::EGRESS);
    let awaited = [
        (Some(rank::PROGRAM), Holder::Rank),
        (Some(workspace::PROGRAM), Holder::Workspace),
        (egress.map(String::as_str), Holder::Egress),
    ];
    let runs_as = ctx.runs_as(target)?;
    for (program, holder) in awaited {
        let Some(program) = program else {
            continue;
        };
        if ctx.runs_as(program)? == runs_as {
            return Ok(Some(holder));
        }
    }
    Ok(None)
}

pub(crate) fn named(holder: Holder, payload: &[u8], name: Vec<u8>) -> Option<Vec<u8>> {
    if holder == Holder::Rank {
        let rank::Op::Find { ask, wait, .. } = abi::decode::<rank::Op>(payload).ok()? else {
            return None;
        };
        let name = Some(name);
        let op = rank::Op::Find { ask, name, wait };
        return Some(abi::encode(&op));
    }
    if holder == Holder::Workspace {
        let mut op = abi::decode::<workspace::Op>(payload).ok()?;
        let (workspace::Op::RouteTo { delivery, .. } | workspace::Op::RouteAsking { delivery, .. }) =
            &mut op
        else {
            return None;
        };
        *delivery = delivery
            .whole()
            .then_some(workspace::Delivery::Named { name })?;
        return Some(abi::encode(&op));
    }
    let mut op = abi::decode::<egress::Op>(payload).ok()?;
    let egress::Op::Request { delivery, .. } = &mut op else {
        return None;
    };
    *delivery = delivery
        .whole()
        .then_some(egress::Delivery::Named { name })?;
    Some(abi::encode(&op))
}

async fn withdraw(ctx: &Ctx, holder: Holder, name: Vec<u8>) -> Result<(), Error> {
    let (target, op) = match holder {
        Holder::Egress => {
            let delivery = egress::Delivery::Named { name };
            let op = egress::Op::Withdraw { delivery };
            (bound(ctx)?, abi::encode(&op))
        }
        Holder::Model => {
            let delivery = model_contract::Delivery::Named { name };
            let op = model_contract::Op::Withdraw { delivery };
            (model_contract::PROGRAM.to_owned(), abi::encode(&op))
        }
        Holder::Rank => {
            let op = rank::Op::Withdraw { name };
            (rank::PROGRAM.to_owned(), abi::encode(&op))
        }
        Holder::Workspace => {
            let delivery = workspace::Delivery::Named { name };
            let op = workspace::Op::Withdraw { delivery };
            (workspace::PROGRAM.to_owned(), abi::encode(&op))
        }
    };
    match ctx.call_raw(target, op).await {
        Err(error) if error.code != code::NOT_FOUND => Err(error),
        Ok(_) | Err(_) => Ok(()),
    }
}

pub(crate) async fn asks_of(ctx: &Ctx, thread: u64, call: &str) -> Result<bool, Error> {
    let of_call = CALL_ASKS.prefix_of(&(thread, call.to_owned()));
    let mut its_own = false;
    for ((_, _, at), holder) in CALL_ASKS.scan(ctx, of_call)? {
        let waiter = Waiter::call(thread, call, at);
        withdraw(ctx, holder, waiter.name()).await?;
        waiter.asks_no_more(ctx);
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
    if let Some(children) = crate::gather::children(ctx, id, call)? {
        let mut any = false;
        for child in children {
            any |= Box::pin(ended(ctx, id, &child.id)).await?;
        }
        return Ok(any);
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
    let by = sender_words(ctx);
    let why = format!(
        "{by} let this call go by LetGo, so harness waits for its answer no more. What it sent may have run or may still run: check before sending it again"
    );
    crate::calls::lost(ctx, id, call, why).await?;
    converse(ctx, id).await;
    Ok(true)
}

async fn run_let_go(ctx: &Ctx, entry: u64) -> Result<(), Error> {
    let booking = BOOKINGS
        .get(ctx, &entry)?
        .ok_or_else(|| not_found(format!("no booked run {entry}")))?;
    may(ctx, booking.agent, booking.thread)?;
    let Some(holder) = RUN_ASKS.get(ctx, &entry)? else {
        return Err(not_found(format!(
            "booked run {entry} waits for no answer that can be withdrawn: Unbook cancels one that has not run yet"
        )));
    };
    let waiter = Waiter::Run { entry };
    withdraw(ctx, holder, waiter.name()).await?;
    waiter.asks_no_more(ctx);
    Ok(())
}
