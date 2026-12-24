//! Runs an account books for a later block: harness holds the scheduler's entry and, when it is
//! due, sends the booked op as that account; what it did, or why the run itself was refused, is
//! kept and told to the conversation it was booked from or its heir, which is how an agent wakes
//! itself. Only who booked cancels it.
use ::program::{
    Cause, Ctx, Error, ExecCtx, QueryCtx, Range, corrupt, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use identity_contract::AccountNumber;
use scheduler_contract as scheduler;
use store::{PageRequest, PageResponse};

use crate::calls::{refusal, relayable};
use crate::conversations::{current, heir};
use crate::state::{BOOKED, BOOKINGS, THREADS};
use crate::tools::interface::answered;
use crate::turns::{append, continue_turn, converse};
use crate::{Body, Booking, HarnessNotice, OwnRun, Ran, ThreadRow};

fn bound_scheduler(ctx: &QueryCtx) -> Result<String, Error> {
    Ok(ctx.env().role(abi::role::SCHEDULER)?.clone())
}

fn runs(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Runs {
        program: ctx.env().program.clone(),
        account,
    };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(&role, &asked)? {
        identity_contract::Reply::Number(Some(number)) if number == account => Ok(()),
        identity_contract::Reply::Number(_) => Err(unauthorized(format!(
            "harness does not run account {account}: set the account's script to call harness before booking a run"
        ))),
        other => Err(unexpected_reply(&role, "Runs", &other)),
    }
}

fn kept(ctx: &QueryCtx, entry: u64) -> Result<Booking, Error> {
    BOOKINGS
        .get(ctx, &entry)?
        .ok_or_else(|| not_found(format!("no booked run {entry}")))
}

fn unran(booking: &Booking) -> Result<(), Error> {
    let Some(ran) = &booking.ran else {
        return Ok(());
    };
    Err(wrong_state(format!(
        "run {} ran at block {}: book a new run instead of cancelling the completed run",
        booking.entry, ran.height
    )))
}

pub(crate) async fn book(
    ctx: &Ctx,
    height: u64,
    target: String,
    payload: Vec<u8>,
    thread: Option<u64>,
) -> Result<(), Error> {
    let agent = ctx.sender_account()?;
    if let Some(id) = thread {
        let theirs = crate::agents::thread(ctx, id)?.agent == agent;
        if !theirs {
            return Err(invalid(format!(
                "conversation {id} is not account {agent}'s: choose a conversation owned by the acting account"
            )));
        }
    }
    runs(ctx, agent)?;
    relayable(ctx, &target, &payload, false)?;
    let due = scheduler::When::Height(height);
    let entry = crate::own_runs::book(ctx, due, OwnRun::Booked).await?;
    let booking = Booking {
        entry,
        agent,
        thread,
        booked: ctx.env().height,
        height,
        target,
        payload,
        ran: None,
    };
    BOOKINGS.put(ctx, &entry, &booking);
    BOOKED.insert(ctx, &(agent, entry));
    ctx.set_return_data(abi::encode(&entry));
    Ok(())
}

pub(crate) async fn unbook(ctx: &Ctx, entry: u64) -> Result<(), Error> {
    let booking = kept(ctx, entry)?;
    let theirs = ctx.sender_account()? == booking.agent;
    if !theirs {
        return Err(unauthorized(format!(
            "run {entry} is account {}'s to cancel",
            booking.agent
        )));
    }
    unran(&booking)?;
    let cancel = scheduler::Op::Cancel { entry };
    ctx.call_raw(bound_scheduler(ctx)?, abi::encode(&cancel))
        .await?;
    BOOKINGS.remove(ctx, &entry);
    BOOKED.remove(ctx, &(booking.agent, entry));
    Ok(())
}

pub(crate) async fn run_booked(ctx: &Ctx) -> Result<(), Error> {
    let cause = ctx.env().cause.clone();
    let by_harness = ctx
        .env()
        .sending_program()
        .is_ok_and(|program| program == ctx.env().program);
    let (Cause::Scheduled { entry }, true) = (cause, by_harness) else {
        return Err(unauthorized(
            "a booked run runs only as harness's own scheduled entry, at its block",
        ));
    };
    let booking = kept(ctx, entry)?;
    unran(&booking)?;
    let relays = relayable(ctx, &booking.target, &booking.payload, false);
    let may_be_sent = relays.and_then(|()| {
        crate::buried::refused(ctx, booking.agent, &booking.target, &booking.payload)
    });
    let sent = match may_be_sent {
        Ok(()) => {
            let (target, payload) = (booking.target.clone(), booking.payload.clone());
            let waiter = crate::let_go::Waiter::Run { entry };
            crate::calls::sent_for(ctx, booking.agent, &waiter, target, payload).await
        }
        Err(refused) => Err(refused),
    };
    let height = ctx.env().height;
    let ran = match sent {
        Ok(output) => Ran {
            height,
            failed: false,
            text: answered(ctx, &booking.target, &booking.payload, &output).to_string(),
        },
        Err(error) => Ran {
            height,
            failed: true,
            text: refusal(&error),
        },
    };
    ended(ctx, kept(ctx, entry)?, ran).await
}

pub(crate) async fn refused(ctx: &Ctx, entry: u64, why: String) -> Result<(), Error> {
    let booking = kept(ctx, entry)?;
    unran(&booking)?;
    let ran = Ran {
        height: ctx.env().height,
        failed: true,
        text: why,
    };
    ended(ctx, booking, ran).await
}

async fn ended(ctx: &Ctx, mut booking: Booking, ran: Ran) -> Result<(), Error> {
    let notice = report(&booking, &ran);
    booking.ran = Some(ran);
    BOOKINGS.put(ctx, &booking.entry, &booking);
    tell(ctx, booking.agent, booking.thread, notice).await
}

fn report(booking: &Booking, ran: &Ran) -> HarnessNotice {
    HarnessNotice::Ran {
        entry: booking.entry,
        booked: booking.booked,
        height: booking.height,
        target: booking.target.clone(),
        failed: ran.failed,
        answer: ran.text.clone(),
    }
}

pub(crate) enum Reach {
    Row(ThreadRow),
    Closed(ThreadRow),
    Nowhere,
}

pub(crate) fn reach(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: Option<u64>,
) -> Result<Reach, Error> {
    let named = match thread {
        Some(id) => THREADS.get(ctx, &id)?,
        None => None,
    };
    Ok(match named {
        Some(closed) if closed.closed => match heir(ctx, closed.id)? {
            Some(taken_by) => Reach::Row(taken_by),
            None => Reach::Closed(closed),
        },
        Some(open) => Reach::Row(open),
        None => current(ctx, agent)?.map_or(Reach::Nowhere, Reach::Row),
    })
}

pub(crate) fn note(
    ctx: &ExecCtx,
    agent: AccountNumber,
    thread: Option<u64>,
    notice: HarnessNotice,
) -> Result<Option<u64>, Error> {
    let body = Body::Harness { notice };
    let mut row = match reach(ctx, agent, thread)? {
        Reach::Row(row) => row,
        Reach::Closed(mut closed) => {
            undelivered(ctx, &mut closed, body.text())?;
            return Ok(None);
        }
        Reach::Nowhere => return Ok(None),
    };
    continue_turn(ctx, &mut row, body, Vec::new())?;
    THREADS.put(ctx, &row.id, &row);
    Ok(Some(row.id))
}

pub(crate) fn undelivered(ctx: &ExecCtx, row: &mut ThreadRow, text: String) -> Result<(), Error> {
    let text = format!("Not delivered, as this conversation is closed: {text}");
    append(ctx, row, Body::Notice { text })?;
    THREADS.put(ctx, &row.id, row);
    Ok(())
}

pub(crate) async fn tell(
    ctx: &Ctx,
    agent: AccountNumber,
    thread: Option<u64>,
    notice: HarnessNotice,
) -> Result<(), Error> {
    if let Some(id) = note(ctx, agent, thread, notice)? {
        converse(ctx, id).await;
    }
    Ok(())
}

pub(crate) fn bookings(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Booking>, Error> {
    BOOKED.range_of(ctx, &agent, page)?.try_map(|(_, entry)| {
        BOOKINGS
            .get(ctx, &entry)?
            .ok_or_else(|| corrupt("booked", &entry.to_be_bytes(), "names a run that is gone"))
    })
}

pub(crate) fn newest(
    ctx: &QueryCtx,
    agent: AccountNumber,
    below: Option<u64>,
    limit: u64,
    pending: bool,
) -> Result<(Vec<Booking>, Option<u64>), Error> {
    let whole = BOOKED.prefix_of(&agent);
    let before = |entry: Option<u64>| match entry {
        Some(entry) => Some(BOOKED.key(&(agent, entry))),
        None => whole.end.clone(),
    };
    let mut found = Vec::new();
    let mut last = below;
    loop {
        let wanted = limit - found.len() as u64;
        let scan = Range::new(whole.start.clone(), before(last));
        let keys = BOOKED.scan(ctx, scan.reverse().limit(wanted))?;
        for (_, entry) in &keys {
            let booking = BOOKINGS.get(ctx, entry)?.ok_or_else(|| {
                corrupt("booked", &entry.to_be_bytes(), "names a run that is gone")
            })?;
            if !pending || booking.ran.is_none() {
                found.push(booking);
            }
        }
        let Some((_, read)) = keys.last() else {
            return Ok((found, None));
        };
        last = Some(*read);
        if (keys.len() as u64) < wanted {
            return Ok((found, None));
        }
        if found.len() as u64 == limit {
            break;
        }
    }
    let older = Range::new(whole.start.clone(), before(last))
        .reverse()
        .limit(1);
    let more = !BOOKED.scan(ctx, older)?.is_empty();
    Ok((found, last.filter(|_| more)))
}

pub(crate) fn booking(ctx: &QueryCtx, entry: u64) -> Result<Option<Booking>, Error> {
    BOOKINGS.get(ctx, &entry)
}
