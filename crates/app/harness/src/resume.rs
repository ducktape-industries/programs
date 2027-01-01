//! Turns and tool calls a node restart or a harness update cut off. Nothing here ends on a count of
//! blocks: new code wakes each turn under way before it (`cut_off.rs`), and harness records what
//! streamed whole, waits again on a call or stream still held, and reruns, fails or asks again.
use ::program::wrong_state;
use ::program::{BlobId, Ctx, EntryId, Error, ExecCtx, Principal, QueryCtx, all, code};
use abi::role::halo::http;
use identity_role::AccountNumber;
use pending_trait::{Delivery, NODE_LOST, WITHDRAWN};
use scheduler_role::When;
use store::LISTED;

use crate::agents::{configured, harnessed_agent, running, thread};
use crate::bookings::note;
use crate::calls::{closed, refusal};
use crate::conversations::conversation;
use crate::model_program;
use crate::routes;
use crate::schema::code_of;
use crate::state::{
    ASKED, ASKED_BY, AWAITED, Awaited, CURRENT, CUT_WATCHES, DROPPED, DROPPED_AT, HEARING, LOOKING,
    MODEL_ASKS, MODEL_FAILURES, PARTIALS, REPORTING, REPORTS, RETRIES, Retry, THREADS, WATCHES,
};
use crate::threads::{ModelAsk, Streaming, streams, unlisten};
use crate::told_managers::{self, Told};
use crate::turns::{append, conclude, converse, deliveries, give_up, say, settle};
use crate::under_way::Standing;
use crate::wire;
use crate::{
    Asking, Body, CallSaid, Flow, HarnessNotice, Op, OwnRun, Partial, ThreadRow, Waiter,
    metadata_as, own_runs,
};

pub(crate) const AUTOMATIC_RETRIES: u32 = 3;
pub(crate) const RETRY_SPACING_MS: u64 = 60 * 1000;

const RETRY_AFTER: &str = "retry-after";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Again {
    Lost,
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wait {
    after: Option<u64>,
    reset: Option<u64>,
}

impl Wait {
    fn until(self, now: u64) -> Option<u64> {
        let after = self
            .after
            .map(|seconds| now.saturating_add(seconds.saturating_mul(1000)));
        let reset = self.reset.map(|seconds| seconds.saturating_mul(1000));
        after.max(reset).filter(|until| *until > now)
    }
}

pub(crate) struct Failure {
    pub cause: Option<Error>,
    pub text: String,
    pub again: Option<Again>,
    pub wait: Option<Wait>,
    pub moves: bool,
    pub limited: bool,
}

impl Failure {
    fn new(text: impl Into<String>, again: Option<Again>) -> Failure {
        Failure {
            cause: None,
            text: text.into(),
            again,
            wait: None,
            moves: false,
            limited: false,
        }
    }

    pub fn last(text: impl Into<String>) -> Failure {
        Failure::new(text, None)
    }

    pub fn lost(text: impl Into<String>) -> Failure {
        Failure::new(text, Some(Again::Lost))
    }

    pub fn busy(text: impl Into<String>) -> Failure {
        Failure::new(text, Some(Again::Busy))
    }

    // a stream the model's service broke or failed
    pub fn broke(text: impl Into<String>) -> Failure {
        Failure {
            moves: true,
            ..Failure::busy(text)
        }
    }

    // the model's own answer: a 429 or a 5xx says it was busy, anything else is final
    pub fn answered(text: String, response: &http::Response) -> Failure {
        let busy = response.status == 429 || response.status >= 500;
        if !busy {
            return Failure::last(text);
        }
        let seconds = |name| header(response, name).and_then(|value| value.parse().ok());
        let told = serde_json::from_slice::<model_wire::Failure>(&response.body);
        let wait = Wait {
            after: seconds(RETRY_AFTER),
            reset: told.ok().and_then(|told| told.reset),
        };
        let asked = wait.after.is_some() || wait.reset.is_some();
        Failure {
            wait: asked.then_some(wait),
            moves: true,
            limited: response.status == 429,
            ..Failure::busy(text)
        }
    }

    pub(crate) fn withdrawn(&self) -> bool {
        let cause = self.cause.as_ref();
        cause.is_some_and(|error| error.code == WITHDRAWN)
    }

    pub fn unreached(error: &Error) -> Failure {
        let said = refusal(error);
        let text = match error.code.as_str() {
            WITHDRAWN => format!("harness withdrew the model call: {said}"),
            NODE_LOST => format!("the model call was lost with its node: {said}"),
            _ => format!("the model was not reached: {said}"),
        };
        let unchanged = error.code == code::INVALID_INPUT || error.code == code::UNAUTHORIZED;
        let framed =
            error.code == code::CAPACITY || error.code == NODE_LOST || error.code == WITHDRAWN;
        let failure = match (unchanged, framed) {
            (true, _) => Failure::last(text),
            (false, true) => Failure::lost(text),
            (false, false) => Failure {
                moves: true,
                ..Failure::lost(text)
            },
        };
        Failure {
            cause: Some(error.clone()),
            ..failure
        }
    }
}

pub(crate) fn header<'a>(response: &'a http::Response, name: &str) -> Option<&'a str> {
    let found = response
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name));
    found.map(|(_, value)| value.trim())
}

pub(crate) fn asking(ctx: &ExecCtx, id: u64, config: BlobId) {
    let ask = ModelAsk {
        made: ctx.env().height,
        config: Some(config),
    };
    MODEL_ASKS.put(ctx, &id, &ask);
    match own_runs::this(ctx) {
        Ok(Some((began, _))) => ASKED_BY.put(ctx, &id, &began),
        Ok(None) | Err(_) => ASKED_BY.remove(ctx, &id),
    }
}

pub(crate) fn awaiting(ctx: &ExecCtx, id: u64, call: &str) {
    let key = (id, call.to_owned());
    let height = ctx.env().height;
    let code = match AWAITED.get(ctx, &key) {
        Ok(Some(awaited)) => awaited.code,
        _ => code_of(ctx, &ctx.env().program).ok(),
    };
    let awaited = Awaited {
        height,
        code,
        deadline: None,
    };
    AWAITED.put(ctx, &key, &awaited);
}

fn lost_why(awaited: &Awaited, code: Option<BlobId>) -> Option<String> {
    let sent = awaited.height;
    let updated = matches!((awaited.code, code), (Some(then), Some(now)) if then != now);
    updated.then(|| {
        format!(
            "harness was updated while this call awaited the answer to what it sent at block {sent}"
        )
    })
}

async fn lost_writes(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let open = AWAITED.scan(ctx, AWAITED.prefix_of(&id))?;
    if open.is_empty() {
        return Ok(());
    }
    let code = code_of(ctx, &ctx.env().program).ok();
    let mut failed = 0usize;
    let mut undecided = false;
    for ((_, call), awaited) in open {
        let Some(why) = lost_why(&awaited, code) else {
            continue;
        };
        match crate::under_way::standing(ctx, id, &call)? {
            Standing::Comes => continue,
            Standing::Undecided => {
                undecided = true;
                continue;
            }
            Standing::Lost => {}
        }
        AWAITED.remove(ctx, &(id, call.clone()));
        let text = format!(
            "{why}, so its answer was lost. It may have run: check, and run it again if it is still needed"
        );
        crate::under_way::lost(ctx, &Waiter::call(id, &call, crate::let_go::OWN))?;
        if closed(ctx, id, &call, Err(text)).await? {
            failed += 1;
        }
    }
    if undecided {
        own_runs::book_next(ctx, OwnRun::Wake { thread: id }).await?;
    }
    if failed == 0 {
        return Ok(());
    }
    let row = thread(ctx, id)?;
    let line = match failed {
        1 => "a tool call's answer was lost to a harness update; harness failed the call, and the model hears why: read the failed call before retrying it".to_owned(),
        count => format!(
            "{count} tool calls' answers were lost to a harness update; harness failed them, and the model hears why: read the failed calls before retrying them"
        ),
    };
    tell(ctx, &row, line).await
}

pub(crate) fn unlistened(ctx: &ExecCtx, id: u64, watch: u64) -> Result<(), Error> {
    unlisten(ctx, id, watch);
    crate::uploads::leave_with_a_closed(ctx, id)
}

const LOST_STREAM: &str = "harness was updated as it let go of this stream, so how it ended went unheard. What it ran may still be running: check before running it again";

async fn lost_streams(ctx: &Ctx, id: u64, since: Option<u64>) -> Result<Vec<Rejoin>, Error> {
    let mut rejoins = Vec::new();
    for stream in streams(ctx, id)? {
        let Streaming {
            watch, call, made, ..
        } = stream;
        if !WATCHES.has(ctx, &watch) {
            unlistened(ctx, id, watch)?;
            let lost = LOST_STREAM.to_owned();
            let gathered = crate::gather::stream_ended(ctx, id, &call, lost, true, None).await?;
            let Some(head) = CUT_WATCHES.get(ctx, &watch)? else {
                continue;
            };
            CUT_WATCHES.remove(ctx, &watch);
            ctx.blob_release_lines(crate::tools::held_for(head.thread, &head.call));
            if gathered.is_none() {
                let notice = HarnessNotice::Call {
                    tool: head.tool.clone(),
                    call: head.call.clone(),
                    about: head.about.clone(),
                    said: CallSaid::Replaced,
                };
                unheard(ctx, id, head.agent, head.thread, notice).await?;
            }
            continue;
        }
        let cut = since.is_some_and(|since| made < since);
        if cut {
            rejoins.push(Rejoin::Watch { watch });
        }
    }
    Ok(rejoins)
}

async fn unheard(
    ctx: &Ctx,
    id: u64,
    agent: AccountNumber,
    thread: u64,
    notice: HarnessNotice,
) -> Result<(), Error> {
    if let Some(told) = note(ctx, agent, Some(thread), notice)?
        && told != id
    {
        crate::unbooked::woken(ctx, told).await;
    }
    Ok(())
}

fn attempts(ctx: &QueryCtx, id: u64) -> Result<u32, Error> {
    Ok(MODEL_FAILURES.get(ctx, &id)?.unwrap_or(0))
}

fn past_allowance(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(attempts(ctx, id)? > AUTOMATIC_RETRIES)
}

pub(crate) fn waits(ctx: &ExecCtx, id: u64) -> Result<bool, Error> {
    let env = ctx.env();
    let Some(retry) = RETRIES.get(ctx, &id)? else {
        return Ok(false);
    };
    let early = env.height < retry.at;
    let held = retry.until.is_some_and(|until| env.time < until);
    Ok(early || held)
}

pub(crate) fn heard(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let spent = past_allowance(ctx, id)?;
    let Some(retry) = RETRIES.get(ctx, &id)?.filter(|_| !spent) else {
        return Ok(());
    };
    let at = ctx.env().height;
    let until = None;
    RETRIES.put(ctx, &id, &Retry { at, until, ..retry });
    Ok(())
}

pub(crate) async fn answered_on(ctx: &Ctx, service: &str, id: u64) {
    let _each_asks_at_its_own_time = asks_sooner(ctx, service, None, Some(id)).await;
}

pub(crate) async fn ask_sooner(
    ctx: &Ctx,
    provider: &str,
    after: Option<Vec<u8>>,
) -> Result<(), Error> {
    asks_sooner(ctx, provider, after, None).await
}

async fn asks_sooner(
    ctx: &Ctx,
    provider: &str,
    after: Option<Vec<u8>>,
    but: Option<u64>,
) -> Result<(), Error> {
    let page = RETRIES.batch(ctx, after.as_deref(), LISTED)?;
    let next = ctx.env().height.saturating_add(1);
    let mut held = Vec::new();
    for (other, retry) in page.rows {
        let not_next = retry.until.is_some() || retry.entry.is_none();
        let asked = ASKED.get(ctx, &other)?;
        let of_it = asked.is_some_and(|lane| lane.provider == provider);
        let asks_now = not_next && of_it && Some(other) != but;
        if asks_now {
            held.push((other, retry));
        }
    }
    let booked = all(held.iter().map(|(other, _)| asked_again(ctx, *other, None))).await;
    for ((other, retry), booked) in held.into_iter().zip(booked) {
        if booked.is_err() {
            crate::unbooked::WAKES.insert(ctx, &other);
        }
        let sooner = Retry {
            at: next,
            until: None,
            entry: booked.ok(),
            ..retry
        };
        RETRIES.put(ctx, &other, &sooner);
    }
    if let Some(after) = page.next {
        let provider = provider.to_owned();
        own_runs::apart(ctx, OwnRun::AskSooner { provider, after }).await;
    }
    Ok(())
}

pub(crate) fn answered(ctx: &ExecCtx, id: u64) {
    RETRIES.remove(ctx, &id);
}

pub(crate) async fn again(ctx: &Ctx, id: u64, failure: Failure) -> Result<(), Error> {
    let mut row = thread(ctx, id)?;
    let Some(why) = failure.again.filter(|_| !row.closed) else {
        give_up(ctx, &mut row, failure.text)?;
        THREADS.put(ctx, &id, &row);
        return Ok(());
    };
    if failure.withdrawn() {
        let text = format!("{}; harness asks the model again at once", failure.text);
        append(ctx, &mut row, Body::Notice { text })?;
        THREADS.put(ctx, &id, &row);
        return Ok(());
    }
    // whoever reads the conversation is told what to do about it, and of no retry that can't succeed
    if let Some(why) = routes::refused(ctx, &row)? {
        give_up(ctx, &mut row, why)?;
        THREADS.put(ctx, &id, &row);
        return Ok(());
    }
    let reason = failure.text.trim_end_matches('.');
    let env = ctx.env();
    let (height, now) = (env.height, env.time);
    let attempt = attempts(ctx, id)?.saturating_add(1);
    MODEL_FAILURES.put(ctx, &id, &attempt);
    if why == Again::Lost {
        crate::talks::came_to_nothing(ctx, &row)?;
    }
    let spent = attempt > AUTOMATIC_RETRIES;
    let until = failure.wait.and_then(|wait| wait.until(now));
    let settled = (failure.limited || spent) && routes::failed(ctx, id)?;
    let moved = failure.moves && settled;
    let until = until.filter(|_| !moved);
    if spent && crate::model_change::active(ctx, id)? {
        let text =
            format!("{reason}; the destination's {AUTOMATIC_RETRIES} automatic retries are spent");
        give_up(ctx, &mut row, text)?;
        THREADS.put(ctx, &id, &row);
        return Ok(());
    }
    let spaced = spent.then(|| now.saturating_add(RETRY_SPACING_MS));
    let not_before = until.max(spaced);
    let at = height.saturating_add(1);
    let booked = asked_again(ctx, id, not_before).await;
    if booked.is_err() {
        crate::unbooked::WAKES.insert(ctx, &id);
    }
    let retry = Retry {
        attempt,
        at,
        until: not_before,
        since: height,
        since_time: now,
        entry: booked.as_ref().ok().copied(),
    };
    RETRIES.put(ctx, &id, &retry);
    let when = match until {
        Some(until) => format!(
            "once the model's wait ends at {} (seconds since the epoch)",
            until.div_ceil(1000)
        ),
        None if spent => format!("in {} seconds", RETRY_SPACING_MS / 1000),
        None if moved => format!("at block {at}, on the ready account used longest ago"),
        None => format!("at block {at}"),
    };
    let said = match &booked {
        Ok(_) => format!("harness asks the model again {when}"),
        Err(error) => format!(
            "asking the model again needs the scheduler, which refused ({}), so harness books it with the next op it runs",
            refusal(error)
        ),
    };
    let text = match spent {
        false => format!("{reason}; {said} (attempt {attempt})"),
        true => format!(
            "{reason}; its {AUTOMATIC_RETRIES} automatic retries are spent, so {said}, then every {} seconds until the model answers; Retry {{ thread: {id} }} asks at once (attempt {attempt})",
            RETRY_SPACING_MS / 1000
        ),
    };
    let kept = match crate::talks::is_talk(ctx, id) {
        true => reason.to_owned(),
        false => text.clone(),
    };
    let first_spent = attempt == AUTOMATIC_RETRIES + 1;
    if first_spent {
        append(ctx, &mut row, Body::Notice { text })?;
        crate::failures::failed(ctx, &row, kept)?;
    } else if spent {
        crate::failures::still_failing(ctx, &row, kept)?;
    } else {
        append(ctx, &mut row, Body::Notice { text })?;
        let named = until.is_some();
        crate::failures::retrying(ctx, &row, kept, attempt, named)?;
    }
    THREADS.put(ctx, &id, &row);
    let first_lost = why == Again::Lost && attempt == 1 && booked.is_ok();
    if first_lost {
        let line = format!("{reason}; it asks the model again {when}");
        tell(ctx, &row, line).await?;
    }
    Ok(())
}

async fn asked_again(ctx: &Ctx, id: u64, not_before: Option<u64>) -> Result<EntryId, Error> {
    let wake = OwnRun::Wake { thread: id };
    match not_before {
        Some(time) => own_runs::book(ctx, When::Time(time), wake).await,
        None => own_runs::book_next(ctx, wake).await,
    }
}

/// Ends what a refused run left of its conversation's step, unless another run is at one now.
pub(crate) async fn unwoken(
    ctx: &Ctx,
    id: u64,
    began: Option<u64>,
    why: String,
) -> Result<(), Error> {
    LOOKING.remove(ctx, &id);
    for (key, _) in HEARING.scan(ctx, HEARING.prefix_of(&id))? {
        HEARING.remove(ctx, &key);
    }
    let row = thread(ctx, id)?;
    let at_rest = row.asking == Asking::Idle;
    let asked_by = ASKED_BY.get(ctx, &id)?.filter(|by| Some(*by) != began);
    let another_asks = asked_by.is_some_and(|by| own_runs::BEGUN.has(ctx, &by));
    let nothing_to_end = (row.closed && at_rest) || (!at_rest && another_asks);
    if nothing_to_end {
        return Ok(());
    }
    let text = format!("harness's own run that goes on with this conversation was refused: {why}");
    crate::turns::broke_off(ctx, id, text).await?;
    book_report(ctx, row.manager).await;
    Ok(())
}

pub(crate) async fn booked(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let retry = RETRIES.get(ctx, &id)?;
    let not_before = retry
        .and_then(|retry| retry.until)
        .filter(|until| *until > ctx.env().time);
    let entry = Some(asked_again(ctx, id, not_before).await?);
    if let Some(retry) = retry {
        RETRIES.put(ctx, &id, &Retry { entry, ..retry });
    }
    Ok(())
}

async fn woken_early(ctx: &Ctx, id: u64, entry: Option<EntryId>) -> Result<(), Error> {
    let now = ctx.env().time;
    let early = RETRIES.get(ctx, &id)?.is_some_and(|retry| {
        let its_own = entry.is_some() && entry == retry.entry;
        its_own && retry.until.is_some_and(|until| now < until)
    });
    match early {
        true => booked(ctx, id).await,
        false => Ok(()),
    }
}

pub(crate) async fn withdraw(ctx: &Ctx, id: u64) -> Result<bool, Error> {
    let mut withdrew = false;
    for delivery in deliveries(ctx, id).into_iter().chain([metadata_as(id)]) {
        withdrew |= withdrawn(ctx, id, delivery).await?;
    }
    Ok(withdrew)
}

pub(crate) async fn withdrawn(ctx: &Ctx, id: u64, delivery: Delivery) -> Result<bool, Error> {
    let Some(model) = model_program::of_conversation(ctx, id)? else {
        return Ok(false);
    };
    let withdrawal = pending_trait::withdrawal(delivery);
    let answer = ctx.call_raw(model, withdrawal.bytes()).await;
    match answer {
        Ok(_) => Ok(true),
        Err(error) if error.code == code::NOT_FOUND => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) async fn rejoin(ctx: &Ctx, id: u64, config: BlobId) -> Option<Result<Vec<u8>, Error>> {
    asking(ctx, id, config);
    let model = match model_program::of_conversation(ctx, id) {
        Ok(model) => model?,
        Err(error) => return Some(Err(error)),
    };
    for delivery in deliveries(ctx, id) {
        let rejoining = pending_trait::rejoining(delivery);
        let answer = ctx.call_raw(model.clone(), rejoining.bytes()).await;
        let held_by_model = !matches!(&answer, Err(error) if error.code == code::NOT_FOUND);
        if held_by_model {
            return Some(answer);
        }
    }
    None
}

pub(crate) enum Rejoin {
    Turn {
        upto: u64,
        config: BlobId,
        cut: String,
    },
    Summary {
        through: u64,
        config: BlobId,
        cut: String,
    },
    Watch {
        watch: u64,
    },
}

pub(crate) fn asked_config(
    ctx: &QueryCtx,
    asked: Option<ModelAsk>,
    row: &ThreadRow,
) -> Result<BlobId, Error> {
    match asked.and_then(|asked| asked.config) {
        Some(config) => Ok(config),
        None => configured_now(ctx, row),
    }
}

pub(crate) async fn recover(
    ctx: &Ctx,
    id: u64,
) -> Result<(crate::turns::Calls, Vec<Rejoin>), Error> {
    let since = crate::cut_off::SINCE.get(ctx)?;
    let agent = thread(ctx, id)?.agent;
    let mut files = crate::copies::settings(ctx, [agent])?;
    files.extend(crate::calls::unrun(ctx, id, agent)?);
    crate::copies::ready_for(ctx, id, files).await?;
    lost_writes(ctx, id).await?;
    let mut rejoins = lost_streams(ctx, id, since).await?;
    let mut calls = crate::calls::unrelayed(ctx, id, since)?;
    let row = thread(ctx, id)?;
    if row.asking == Asking::Idle {
        return Ok((calls, rejoins));
    }
    let asked = MODEL_ASKS.get(ctx, &id)?;
    let made = asked.as_ref().map(|asked| asked.made);
    let Some(since) = since.filter(|since| made.is_none_or(|made| made < *since)) else {
        return Ok((calls, rejoins));
    };
    let streamed_whole = PARTIALS
        .get(ctx, &id)?
        .is_some_and(|partial| streamed(&partial));
    let cut = match made {
        Some(made) => format!(
            "the model call made at block {made} was cut off: harness's code changed by block {since}"
        ),
        None => "the model call was cut off by a harness update".to_owned(),
    };
    match row.asking {
        Asking::Idle => {}
        Asking::Compacting { through } => {
            let config = asked_config(ctx, asked, &row)?;
            rejoins.push(Rejoin::Summary {
                through,
                config,
                cut,
            });
        }
        Asking::Asked { upto } if !streamed_whole => {
            let config = asked_config(ctx, asked, &row)?;
            rejoins.push(Rejoin::Turn { upto, config, cut });
        }
        Asking::Asked { upto } => {
            let config = asked_config(ctx, asked, &row)?;
            asking(ctx, id, config);
            withdraw(ctx, id).await?;
            let read = move |partial: Option<Partial>| match partial.filter(streamed) {
                Some(partial) => Ok(wire::folded(partial)),
                None => Err(Failure::lost(cut)),
            };
            calls.extend(conclude(ctx, id, upto, config, read).await?);
        }
        Asking::Learning => {
            withdraw(ctx, id).await?;
            let mut row = row;
            settle(ctx, &mut row)?;
            THREADS.put(ctx, &id, &row);
            again(ctx, id, Failure::lost(cut)).await?;
        }
        Asking::Running => {
            let mut row = row;
            settle(ctx, &mut row)?;
            THREADS.put(ctx, &id, &row);
        }
    }
    Ok((calls, rejoins))
}

pub(crate) fn streamed(partial: &Partial) -> bool {
    matches!(
        partial.flow,
        Flow::Ended | Flow::Overflowed | Flow::Pictures { .. }
    )
}

fn configured_now(ctx: &QueryCtx, row: &ThreadRow) -> Result<BlobId, Error> {
    let agent = harnessed_agent(ctx, row.agent)?;
    let path = agent.map(|agent| agent.path).unwrap_or_default();
    if configured(ctx, &path)?.config().is_none() {
        return Err(wrong_state(format!(
            "thread {}'s model call was cut off, and its agent's configuration {path} can't be read",
            row.id
        )));
    }
    Ok(crate::copies::head(ctx)?.id())
}

pub(crate) fn queue_report(
    ctx: &ExecCtx,
    manager: AccountNumber,
    thread: u64,
    line: String,
) -> Result<bool, Error> {
    let heard_by_an_agent = running(ctx, manager)?.is_some();
    if heard_by_an_agent {
        REPORTS.put(ctx, &(manager, thread), &line);
    }
    Ok(heard_by_an_agent)
}

pub(crate) fn queue_failure_report(
    ctx: &ExecCtx,
    row: &ThreadRow,
    line: String,
) -> Result<bool, Error> {
    let manager_hears_in_it = CURRENT.get(ctx, &row.manager)? == Some(row.id);
    if manager_hears_in_it {
        return Ok(false);
    }
    queue_report(ctx, row.manager, row.id, line)
}

/// Tells the manager of `agent` that it dropped a direct message: a person as a notice, an agent in
/// its conversation, behind those it is still to be told of. A message's number counts within its
/// own room, so that queue numbers them itself.
pub(crate) fn dropped(
    ctx: &ExecCtx,
    manager: AccountNumber,
    agent: AccountNumber,
    said: &messaging_trait::Message,
    line: String,
) -> Result<(), Error> {
    if running(ctx, manager)?.is_some() {
        let newest = DROPPED.prefix_of(&(manager, agent)).reverse().limit(1);
        let last = DROPPED.scan(ctx, newest)?.pop();
        let turn = last.map_or(0, |((_, _, turn), _)| turn + 1);
        let message = (manager, agent, turn);
        DROPPED.put(ctx, &message, &line);
        DROPPED_AT.put(ctx, &message, &crate::timelines::address(said).resource);
        return Ok(());
    }
    let told = Told {
        title: "A direct message was not answered".to_owned(),
        body: line,
        link: crate::messages::link(ctx, said),
    };
    let id = format!("{agent}-{}", said.message_id);
    told_managers::tell(ctx, manager, &id, said.author.account(), &told)
}

pub(crate) async fn book_report(ctx: &Ctx, manager: AccountNumber) {
    let Ok(reports) = REPORTS.scan(ctx, REPORTS.prefix_of(&manager)) else {
        return;
    };
    let Ok(dropped) = DROPPED.scan(ctx, DROPPED.prefix_of(&manager)) else {
        return;
    };
    let empty = reports.is_empty() && dropped.is_empty();
    let booked_or_empty = REPORTING.has(ctx, &manager) || empty;
    if booked_or_empty {
        return;
    }
    match own_runs::book_next(ctx, OwnRun::Report { manager }).await {
        Ok(_) => REPORTING.insert(ctx, &manager),
        Err(_) => crate::unbooked::REPORTS.insert(ctx, &manager),
    }
}

async fn tell(ctx: &Ctx, row: &ThreadRow, line: String) -> Result<(), Error> {
    let line = format!(
        "thread {} ({}, agent {}): {line}",
        row.id, row.title, row.agent
    );
    let queued = queue_failure_report(ctx, row, line)?;
    let unbooked = queued && !REPORTING.has(ctx, &row.manager);
    if unbooked {
        let manager = row.manager;
        match own_runs::book_next(ctx, OwnRun::Report { manager }).await {
            Ok(_) => REPORTING.insert(ctx, &row.manager),
            Err(_) => {
                let report = Op::Report { manager };
                ctx.emit(&ctx.env().program, &report, ::program::Reply::None);
            }
        }
    }
    Ok(())
}

pub(crate) async fn retry(ctx: Ctx, id: u64) -> Result<(), Error> {
    let row = thread(&ctx, id)?;
    if row.closed {
        return Err(wrong_state("a closed conversation cannot be retried"));
    }
    if crate::external::is_external(&ctx, id) {
        return Err(wrong_state(
            "a conversation its agent keeps outside harness runs its loop there: harness has nothing to retry",
        ));
    }
    let active = running(&ctx, row.agent)?.is_some();
    if !active {
        return Err(wrong_state(
            "a conversation whose agent is not active cannot be retried",
        ));
    }
    let failed = crate::failures::unresolved(&ctx, &row)?;
    let withdrew = !failed && withdraw(&ctx, id).await?;
    if !failed && !withdrew {
        return Err(wrong_state(
            "Retry picks up a conversation whose model ask failed or still waits on the model, and this one does neither; use Resume to kick one that stopped, or ChangeModel again to retry a failed model change",
        ));
    }
    MODEL_FAILURES.remove(&ctx, &id);
    RETRIES.remove(&ctx, &id);
    if let Ok(by) = ctx.sender_account() {
        crate::talks::is_here(&ctx, id, by)?;
    }
    resume(ctx, id).await
}

pub(crate) async fn resume(ctx: Ctx, id: u64) -> Result<(), Error> {
    thread(&ctx, id)?;
    if crate::external::is_external(&ctx, id) {
        return Ok(());
    }
    match own_runs::this(&ctx)? {
        Some((_, begun)) => woken(&ctx, id, begun.entry).await,
        None => {
            if crate::whole_turns::lost_its_talk(&ctx, id)? {
                withdraw(&ctx, id).await?;
            }
            let_go(&ctx, id);
            picked_up(&ctx, id)?;
            own_runs::go_on(&ctx, id).await;
            Ok(())
        }
    }
}

async fn woken(ctx: &Ctx, id: u64, entry: Option<EntryId>) -> Result<(), Error> {
    woken_early(ctx, id, entry).await?;
    crate::idle_compaction::checked(ctx, id, entry).await?;
    converse(ctx, id).await;
    spent(ctx, id, entry)
}

fn spent(ctx: &ExecCtx, id: u64, entry: Option<EntryId>) -> Result<(), Error> {
    let Some(retry) = RETRIES.get(ctx, &id)? else {
        return Ok(());
    };
    let its_own = entry.is_some() && entry == retry.entry;
    let asked_nothing = its_own && thread(ctx, id)?.asking == Asking::Idle;
    if asked_nothing {
        RETRIES.remove(ctx, &id);
    }
    Ok(())
}

fn let_go(ctx: &ExecCtx, id: u64) {
    let spent = past_allowance(ctx, id).unwrap_or(true);
    if !spent {
        RETRIES.remove(ctx, &id);
    }
}

fn picked_up(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let left_to_its_own_wake = RETRIES.get(ctx, &id)?.is_some();
    if left_to_its_own_wake {
        return Ok(());
    }
    let mut row = thread(ctx, id)?;
    crate::failures::picked_up(ctx, &mut row)?;
    THREADS.put(ctx, &id, &row);
    Ok(())
}

pub(crate) async fn report(ctx: Ctx, manager: AccountNumber) -> Result<(), Error> {
    REPORTING.remove(&ctx, &manager);
    let reports = REPORTS.scan(&ctx, REPORTS.prefix_of(&manager))?;
    let dropped = DROPPED.scan(&ctx, DROPPED.prefix_of(&manager))?;
    if reports.is_empty() && dropped.is_empty() {
        return Ok(());
    }
    let turns = (!reports.is_empty()).then(|| {
        let lines: Vec<String> = reports
            .iter()
            .map(|(_, line)| format!("- {line}"))
            .collect();
        let turns = match lines.len() {
            1 => "a turn".to_owned(),
            count => format!("{count} turns"),
        };
        format!("harness reports {turns}:\n{}", lines.join("\n"))
    });
    let messages = dropped
        .iter()
        .map(|(key, line)| (key, format!("harness reports: {line}")));
    if let Some(agent) = running(&ctx, manager)? {
        let mut row = conversation(&ctx, &agent, "")?;
        let author = own_account(&ctx)?;
        if let Some(text) = turns {
            let author = author.clone();
            say(&ctx, &mut row, Body::Post { author, text })?;
        }
        for (key, text) in messages {
            let told = told_of(&ctx, key, &author, text)?;
            say(&ctx, &mut row, told)?;
        }
        THREADS.put(&ctx, &row.id, &row);
        for (key, _) in &reports {
            REPORTS.remove(&ctx, key);
        }
        for (key, _) in &dropped {
            DROPPED.remove(&ctx, key);
            DROPPED_AT.remove(&ctx, key);
        }
        own_runs::go_on(&ctx, row.id).await;
        return Ok(());
    }
    let parts = turns.into_iter().chain(messages.map(|(_, text)| text));
    let text = parts.collect::<Vec<_>>().join("\n\n");
    let told = Told {
        title: "Harness report".to_owned(),
        body: text,
        link: None,
    };
    let id = format!("{manager}-{}", ctx.env().height);
    told_managers::tell(&ctx, manager, &id, None, &told)?;
    for (key, _) in reports {
        REPORTS.remove(&ctx, &key);
    }
    for (key, _) in dropped {
        DROPPED.remove(&ctx, &key);
        DROPPED_AT.remove(&ctx, &key);
    }
    Ok(())
}

/// A message an agent dropped, told to the agent that manages it at the place it was said, so it is
/// read by whom that place lets in.
fn told_of(
    ctx: &QueryCtx,
    message: &(AccountNumber, AccountNumber, u64),
    author: &Principal,
    text: String,
) -> Result<Body, Error> {
    let Some(at) = DROPPED_AT.get(ctx, message)? else {
        let author = author.clone();
        return Ok(Body::Post { author, text });
    };
    let place = crate::agents::spot(ctx, at, None);
    Ok(crate::agents::notice_at(ctx, place, author, text))
}

pub(crate) fn own_account(ctx: &QueryCtx) -> Result<Principal, Error> {
    let own = identity_role::account_of(ctx, &ctx.env().program)?;
    Ok(own.map_or(Principal::Root, Principal::Account))
}
