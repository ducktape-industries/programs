//! Runs an account books for a later block: harness holds the scheduler's entry and, when it is
//! due, sends the booked op as that account; what it did is kept and told to the conversation it
//! was booked from or its heir, which is how an agent wakes itself. Only who booked cancels it.
use ::program::{
    Cause, Ctx, Error, ExecCtx, Principal, QueryCtx, Range, corrupt, invalid, not_found,
    unauthorized, unexpected_reply, wrong_state,
};
use identity_contract::AccountNumber;
use scheduler_contract as scheduler;
use store::{PageRequest, PageResponse};

use crate::calls::{refusal, relayable};
use crate::conversations::{current, heir};
use crate::state::{BOOKED, BOOKINGS, THREADS};
use crate::tools::interface::answered;
use crate::turns::{append, continue_turn, converse};
use crate::{Body, Booking, Op, Ran, ThreadRow};

fn bound_scheduler(ctx: &QueryCtx) -> Result<String, Error> {
    Ok(ctx.env().role(abi::role::SCHEDULER)?.clone())
}

fn runs(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::Runs {
        program: ctx.env().program.clone(),
        account,
    };
    match ctx.query::<identity::Query, identity::Reply>(&role, &asked)? {
        identity::Reply::Number(Some(number)) if number == account => Ok(()),
        identity::Reply::Number(_) => Err(unauthorized(format!(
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
    let schedule = scheduler::Op::Schedule {
        height,
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::RunBooked),
    };
    let bound = bound_scheduler(ctx)?;
    let answer = ctx.call_raw(bound.clone(), abi::encode(&schedule)).await?;
    let entry: u64 = abi::decode(&answer)
        .map_err(|fault| unexpected_reply(&bound, "Schedule", &fault.sentence))?;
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
    let sent = match relayable(ctx, &booking.target, &booking.payload, false) {
        Ok(()) => {
            let (target, payload) = (booking.target.clone(), booking.payload.clone());
            crate::calls::sent_for(ctx, booking.agent, target, payload).await
        }
        Err(refused) => Err(refused),
    };
    let sent_wake = match (&sent, booking.target == wake::PROGRAM) {
        (Ok(_), true) => abi::decode::<wake::Op>(&booking.payload).ok(),
        _ => None,
    };
    if let Some(wake::Op::Cancel { id }) = sent_wake {
        crate::waits::cancelled(ctx, id)?;
    }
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
    let mut booking = kept(ctx, entry)?;
    let text = report(&booking, &ran);
    booking.ran = Some(ran);
    BOOKINGS.put(ctx, &entry, &booking);
    tell(ctx, booking.agent, booking.thread, text).await
}

fn report(booking: &Booking, ran: &Ran) -> String {
    let Booking {
        entry,
        booked,
        height,
        target,
        ..
    } = booking;
    match ran.failed {
        false => format!(
            "Your run {entry}, booked at block {booked} for block {height}, ran as you: {target} answered {}",
            ran.text
        ),
        true => format!(
            "Your run {entry}, booked at block {booked} for block {height}, was refused with {}: correct the problem and book a new run",
            ran.text
        ),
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
    text: String,
) -> Result<Option<u64>, Error> {
    let mut row = match reach(ctx, agent, thread)? {
        Reach::Row(row) => row,
        Reach::Closed(mut closed) => {
            undelivered(ctx, &mut closed, text)?;
            return Ok(None);
        }
        Reach::Nowhere => return Ok(None),
    };
    let author = Principal::Root;
    continue_turn(ctx, &mut row, Body::Post { author, text }, Vec::new())?;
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
    text: String,
) -> Result<(), Error> {
    if let Some(id) = note(ctx, agent, thread, text)? {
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
