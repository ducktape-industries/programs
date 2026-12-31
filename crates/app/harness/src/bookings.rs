//! Runs an account books for a later block: harness holds the scheduler's entry and, when it is
//! due, sends the booked op as that account; what it did, or why the run itself was refused, is
//! kept and told to the conversation it was booked from or its heir, which is how an agent wakes
//! itself. Only who booked cancels it.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, Range, corrupt, invalid, not_found, unauthorized, wrong_state,
};
use identity_role::AccountNumber;
use scheduler_role as scheduler;
use store::{PageRequest, PageResponse};

use crate::calls::{refusal, relayable};
use crate::conversations::{current, heir};
use crate::errands::{self, Errand};
use crate::own_runs;
use crate::speaks::Sending;
use crate::state::{AHEAD, AHEAD_KEPT, BOOKED, BOOKED_FOR, BOOKINGS, HEIRS, THREADS, UNDER_WAY};
use crate::tools::Write;
use crate::tools::deeds::{Deeds, posts_in};
use crate::tools::interface::answered;
use crate::turns::{append, continue_turn};
use crate::{Body, Booking, HarnessNotice, OWN_NOTE, OwnRun, Ran, ThreadRow};

fn bound_scheduler(ctx: &QueryCtx) -> Result<String, Error> {
    Ok(ctx.env().role(abi::role::SCHEDULER)?.clone())
}

fn runs(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    match crate::agents::running(ctx, account)? {
        Some(_) => Ok(()),
        None => Err(unauthorized(format!(
            "harness does not run account {account}: set the account's script to call harness before booking a run"
        ))),
    }
}

fn kept(ctx: &QueryCtx, entry: u64) -> Result<Booking, Error> {
    BOOKINGS
        .get(ctx, &entry)?
        .ok_or_else(|| not_found(format!("no booked run {entry}")))
}

pub(crate) fn ahead(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<u64>, Error> {
    if AHEAD_KEPT.has(ctx, &agent) {
        let ahead = AHEAD.scan(ctx, AHEAD.prefix_of(&agent))?;
        return Ok(ahead.into_iter().map(|(_, entry)| entry).collect());
    }
    let mut ahead = Vec::new();
    for (_, entry) in BOOKED.scan(ctx, BOOKED.prefix_of(&agent))? {
        if booked(ctx, entry)?.ran.is_none() {
            ahead.push(entry);
        }
    }
    Ok(ahead)
}

pub(crate) fn any_ahead_of(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: u64,
) -> Result<bool, Error> {
    for entry in ahead(ctx, agent)? {
        if booked(ctx, entry)?.thread == Some(thread) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn no_more_ahead(ctx: &ExecCtx, booking: &Booking) -> Result<(), Error> {
    keep_ahead(ctx, booking, false)?;
    match booking.thread {
        Some(thread) => crate::uploads::leave_with_a_closed(ctx, thread),
        None => Ok(()),
    }
}

fn keep_ahead(ctx: &ExecCtx, booking: &Booking, holds: bool) -> Result<(), Error> {
    if !AHEAD_KEPT.has(ctx, &booking.agent) {
        for entry in ahead(ctx, booking.agent)? {
            AHEAD.insert(ctx, &(booking.agent, entry));
        }
        AHEAD_KEPT.insert(ctx, &booking.agent);
    }
    let key = (booking.agent, booking.entry);
    match holds {
        true => AHEAD.insert(ctx, &key),
        false => AHEAD.remove(ctx, &key),
    }
    Ok(())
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

pub(crate) enum Due {
    At(u64),
    For(u64),
}

pub(crate) async fn book(
    ctx: &Ctx,
    due: Due,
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
    let (when, height) = match due {
        Due::At(height) => (scheduler::When::Height(height), height),
        Due::For(time) => (scheduler::When::Time(time), ctx.env().height),
    };
    let entry = own_runs::book_for(ctx, agent, when, OwnRun::Booked).await?;
    if let Due::For(time) = due {
        BOOKED_FOR.put(ctx, &entry, &time);
    }
    if let Some(id) = thread {
        crate::light::booked(ctx, id, entry)?;
    }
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
    keep_ahead(ctx, &booking, true)?;
    BOOKINGS.put(ctx, &entry, &booking);
    BOOKED.insert(ctx, &(agent, entry));
    ctx.set_return_data(abi::encode(&entry));
    Ok(())
}

pub(crate) fn noted(ctx: &ExecCtx, text: &str) -> Result<(), Error> {
    if text.trim().is_empty() {
        return Err(invalid(
            "a note to yourself carries text: say what you are to do when it wakes you",
        ));
    }
    ctx.set_return_data(abi::encode(&format!("{OWN_NOTE}\n{text}")));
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
    if UNDER_WAY.has(ctx, &entry) {
        return Err(wrong_state(format!(
            "run {entry} started at block {} and waits for its answer: what it sent went out, so it can no longer be cancelled",
            booking.height
        )));
    }
    let cancel = scheduler::Op::Cancel { entry };
    ctx.call_raw(bound_scheduler(ctx)?, abi::encode(&cancel))
        .await?;
    no_more_ahead(ctx, &booking)?;
    BOOKED_FOR.remove(ctx, &entry);
    BOOKINGS.remove(ctx, &entry);
    crate::light::BOOKED_AT.remove(ctx, &entry);
    BOOKED.remove(ctx, &(booking.agent, entry));
    Ok(())
}

fn begun(ctx: &ExecCtx, mut booking: Booking) -> Booking {
    if BOOKED_FOR.has(ctx, &booking.entry) {
        BOOKED_FOR.remove(ctx, &booking.entry);
        booking.height = ctx.env().height;
        BOOKINGS.put(ctx, &booking.entry, &booking);
    }
    booking
}

pub(crate) async fn run_booked(ctx: &Ctx) -> Result<(), Error> {
    let its_entry = own_runs::this(ctx)?.and_then(|(_, begun)| begun.entry);
    let Some(entry) = its_entry else {
        return Err(unauthorized(
            "a booked run runs only as harness's own scheduled entry, at its block",
        ));
    };
    let booking = kept(ctx, entry)?;
    unran(&booking)?;
    let booking = begun(ctx, booking);
    let said = match goes(ctx, &booking) {
        Ok(Goes::Out(does)) => sent(ctx, &booking, does).await,
        Ok(Goes::ToAnother { writer, errand }) => {
            let told = errands::hand(ctx, booking.agent, writer, vec![errand]);
            told.map(|told| errands::answer(told).to_string())
        }
        Err(refused) => Err(refused),
    };
    let said = said.map_err(|error| refusal(&error));
    did(ctx, entry, said).await
}

/// Where the op of a run that is due goes: another conversation may talk by now where its words are for.
enum Goes {
    Out(Deeds),
    ToAnother { writer: u64, errand: Errand },
}

fn goes(ctx: &QueryCtx, booking: &Booking) -> Result<Goes, Error> {
    relayable(ctx, &booking.target, &booking.payload, false)?;
    let write = Write {
        target: booking.target.clone(),
        payload: booking.payload.clone(),
        rollback: false,
    };
    let does = Deeds::of(ctx, &write.target, &write.payload)?;
    if let Some(writer) = booking.thread {
        if let Some(errand) = errands::of(ctx, booking.agent, writer, &write, &does)? {
            return Ok(Goes::ToAnother { writer, errand });
        }
        crate::speaks::taking_refused(ctx, booking.agent, writer, &write.target, &write.payload)?;
    }
    crate::buried::refused(ctx, booking.agent, &does, crate::buried::When::Now)?;
    Ok(Goes::Out(does))
}

async fn sent(ctx: &Ctx, booking: &Booking, does: Deeds) -> Result<String, Error> {
    let Booking { entry, agent, .. } = *booking;
    let (target, payload) = (&booking.target, &booking.payload);
    let posts = posts_in(&[does]);
    let sending = booking.thread.map(|writer| {
        let call = format!("booked-{entry}");
        Sending::begun(ctx, agent, writer, &call, posts)
    });
    UNDER_WAY.insert(ctx, &entry);
    let waiter = crate::Waiter::Run { entry };
    let sent = crate::calls::sent_for(ctx, agent, &waiter, target.clone(), payload.clone()).await;
    let sent = match sent {
        Ok(sent) => sent,
        Err(error) => {
            if let Some(sending) = sending {
                sending.refused(ctx);
            }
            return Err(error);
        }
    };
    let answer = answered(ctx, target, payload, &sent.output);
    if let Some(sending) = sending {
        sending.stands(ctx);
    }
    Ok(crate::under_way::followed(
        answer.to_string(),
        &sent.started,
    ))
}

async fn did(ctx: &Ctx, entry: u64, said: Result<String, String>) -> Result<(), Error> {
    let ran = Ran {
        height: ctx.env().height,
        failed: said.is_err(),
        text: said.unwrap_or_else(|why| why),
    };
    ended(ctx, kept(ctx, entry)?, ran).await
}

pub(crate) async fn answered_late(
    ctx: &Ctx,
    entry: u64,
    said: Result<String, String>,
) -> Result<(), Error> {
    match BOOKINGS.get(ctx, &entry)? {
        Some(booking) if booking.ran.is_none() => did(ctx, entry, said).await,
        Some(_) | None => Ok(()),
    }
}

pub(crate) async fn refused(ctx: &Ctx, entry: u64, why: String) -> Result<(), Error> {
    let booking = kept(ctx, entry)?;
    unran(&booking)?;
    let booking = begun(ctx, booking);
    let text = match UNDER_WAY.has(ctx, &entry) {
        true => format!(
            "harness's run of it was refused after it had sent the op: {why}. The op may have run: check before you send it again"
        ),
        false => why,
    };
    let ran = Ran {
        height: ctx.env().height,
        failed: true,
        text,
    };
    ended(ctx, booking, ran).await
}

async fn ended(ctx: &Ctx, mut booking: Booking, ran: Ran) -> Result<(), Error> {
    let notice = report(&booking, &ran);
    UNDER_WAY.remove(ctx, &booking.entry);
    no_more_ahead(ctx, &booking)?;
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
            None => match current(ctx, agent)? {
                Some(main) => Reach::Row(main),
                None => Reach::Closed(closed),
            },
        },
        Some(open) => Reach::Row(open),
        None => current(ctx, agent)?.map_or(Reach::Nowhere, Reach::Row),
    })
}

/// Whether what a run booked for `thread` did is told to `row` (`reach`), asked without reading a
/// conversation that leads to no other.
pub(crate) fn reaches(
    ctx: &QueryCtx,
    row: &ThreadRow,
    is_current: bool,
    thread: Option<u64>,
) -> Result<bool, Error> {
    let its_own = thread == Some(row.id);
    if row.closed || its_own {
        return Ok(!row.closed);
    }
    let was_taken_over = thread.is_some_and(|id| HEIRS.has(ctx, &id));
    if !is_current && !was_taken_over {
        return Ok(false);
    }
    let reached = reach(ctx, row.agent, thread)?;
    Ok(matches!(reached, Reach::Row(told) if told.id == row.id))
}

pub(crate) fn note(
    ctx: &ExecCtx,
    agent: AccountNumber,
    thread: Option<u64>,
    notice: HarnessNotice,
) -> Result<Option<u64>, Error> {
    let mut row = match reach(ctx, agent, thread)? {
        Reach::Row(row) | Reach::Closed(row) => row,
        Reach::Nowhere => return Ok(None),
    };
    crate::private_work::told(ctx, row.id, thread, &notice);
    let body = Body::Harness { notice };
    if row.closed {
        undelivered(ctx, &mut row, body.text())?;
        return Ok(None);
    }
    continue_turn(ctx, &mut row, body, Vec::new())?;
    THREADS.put(ctx, &row.id, &row);
    Ok(Some(row.id))
}

/// How the words of a notice open that a closed conversation keeps and does not hear.
pub(crate) const NOT_DELIVERED: &str = "Not delivered, as this conversation is closed: ";

fn undelivered(ctx: &ExecCtx, row: &mut ThreadRow, text: String) -> Result<(), Error> {
    let text = format!("{NOT_DELIVERED}{text}");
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
        own_runs::go_on(ctx, id).await;
    }
    Ok(())
}

pub(crate) fn bookings(
    ctx: &QueryCtx,
    sight: &crate::sight::Sight,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Booking>, Error> {
    BOOKED
        .range_of(ctx, &agent, page)?
        .try_map(|(_, entry)| sight.booking(booked(ctx, entry)?))
}

pub(crate) fn booked(ctx: &QueryCtx, entry: u64) -> Result<Booking, Error> {
    BOOKINGS
        .get(ctx, &entry)?
        .ok_or_else(|| corrupt("booked", &entry.to_be_bytes(), "names a run that is gone"))
}

pub(crate) fn newest(
    ctx: &QueryCtx,
    agent: AccountNumber,
    below: Option<u64>,
    limit: u64,
    pending: bool,
) -> Result<(Vec<Booking>, Option<u64>), Error> {
    let wanted = limit.saturating_add(1);
    let unkept = pending && !AHEAD_KEPT.has(ctx, &agent);
    let mut entries: Vec<u64> = match unkept {
        true => {
            let ahead = ahead(ctx, agent)?.into_iter().rev();
            let ahead = ahead.filter(|entry| below.is_none_or(|below| *entry < below));
            ahead
                .take(usize::try_from(wanted).unwrap_or(usize::MAX))
                .collect()
        }
        false => {
            let of = if pending { &AHEAD } else { &BOOKED };
            let whole = of.prefix_of(&agent);
            let end = below.map_or(whole.end, |entry| Some(of.key(&(agent, entry))));
            let scan = Range::new(whole.start, end).reverse().limit(wanted);
            let entries = of.scan(ctx, scan)?.into_iter();
            entries.map(|(_, entry)| entry).collect()
        }
    };
    let more = entries.len() as u64 > limit;
    entries.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let last = entries.last().copied().filter(|_| more);
    let rows = entries.into_iter().map(|entry| booked(ctx, entry));
    Ok((rows.collect::<Result<Vec<_>, _>>()?, last))
}

pub(crate) fn booked_for(ctx: &QueryCtx, entry: u64) -> Result<Option<u64>, Error> {
    BOOKED_FOR.get(ctx, &entry)
}

pub(crate) fn booking(
    ctx: &QueryCtx,
    sight: &crate::sight::Sight,
    entry: u64,
) -> Result<Option<Booking>, Error> {
    let booking = BOOKINGS.get(ctx, &entry)?;
    booking.map(|booking| sight.booking(booking)).transpose()
}
