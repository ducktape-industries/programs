//! Tool calls that wake their conversation later: a tool file whose last step streams (`Run::Streamed`)
//! is answered at once, a run of harness's own (`Op::Watch`) sends the stream's request, and what is
//! heard (`Op::Heard`) wakes it, but for how a compute run goes on, whose end comes by itself, and the
//! end of a call of a gather, which the gather answers with (`gather::stream_ended`).
use ::program::within::{Sealed, filler};
use ::program::{Ctx, Error, ExecCtx, ProgramId, QueryCtx, code, not_found, unauthorized};
use abi::role::halo::http;
use pending_trait::{Delivery, Event};
use runner_trait::Note;
use serde_json::{Value, json};

use crate::bookings::tell;
use crate::calls::refusal;
use crate::public_activity::Does;
use crate::state::{STREAMS_FROM, Streamed, WATCH_COUNT, WATCHES, Watching};
use crate::threads::{Streaming, called_again, listen};
use crate::{Body, CallSaid, HarnessNotice, OwnRun, ThreadRow, heard_as, tools};

pub(crate) async fn open(
    ctx: &Ctx,
    thread: &ThreadRow,
    call: &str,
    tool: &str,
    request: Streamed,
    about: String,
    does: &Does,
) -> Result<Value, Error> {
    let watch = WATCH_COUNT.get(ctx)?.unwrap_or(0) + 1;
    let wakes = match &request {
        Streamed::Run { .. } => WAKES_AT_ITS_END,
        Streamed::Egress(_) | Streamed::Tool(_) => WAKES_AT_EACH_NOTE,
    };
    crate::own_runs::book_here(ctx, OwnRun::Watch { watch }).await?;
    WATCH_COUNT.put(ctx, &watch);
    let row = Watching {
        thread: thread.id,
        agent: thread.agent,
        call: call.to_owned(),
        tool: tool.to_owned(),
        about: about.clone(),
        request,
    };
    WATCHES.put(ctx, &watch, &row);
    let stream = Streaming {
        watch,
        call: call.to_owned(),
        does: Some(does.clone()),
        made: ctx.env().height.saturating_add(1),
    };
    listen(ctx, thread.id, stream);
    Ok(json!({
        "streaming": true,
        "watch": watch,
        "about": about,
        "wakes": wakes,
    }))
}

const WAKES_AT_EACH_NOTE: &str =
    "this conversation gets a message for each note the stream sends, then one when it ends";
const WAKES_AT_ITS_END: &str = "this conversation gets a message when it ends, and one before only if no computer takes it or it loses the one it had; how it goes on meanwhile is read with whatever comes next";

pub(crate) fn only_says_how_its_run_goes_on(
    ctx: &QueryCtx,
    thread: u64,
    body: &Body,
) -> Result<bool, Error> {
    let Body::Harness {
        notice: HarnessNotice::Call { call, said, .. },
    } = body
    else {
        return Ok(false);
    };
    let CallSaid::Notes { said } = said else {
        return Ok(false);
    };
    let Ok(note) = serde_json::from_str::<Note>(said) else {
        return Ok(false);
    };
    Ok(!may_find_no_computer(&note) && listens_to_a_run(ctx, thread, call)?)
}

fn may_find_no_computer(note: &Note) -> bool {
    let none_takes_it = note
        .accepted
        .as_ref()
        .is_some_and(|run| run.waits.is_some());
    none_takes_it || note.requeued.is_some()
}

fn listens_to_a_run(ctx: &QueryCtx, thread: u64, call: &str) -> Result<bool, Error> {
    for stream in crate::threads::streams(ctx, thread)? {
        let of_call = WATCHES.get(ctx, &stream.watch)?;
        let is_its_run =
            |row: Watching| row.call == call && matches!(row.request, Streamed::Run { .. });
        if of_call.is_some_and(is_its_run) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn streams(ctx: &QueryCtx, thread: u64, call: &str) -> Result<bool, Error> {
    Ok(watch_of(ctx, thread, call)?.is_some())
}

/// The watch of the stream a call opened, until that ends.
pub(crate) fn watch_of(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Option<u64>, Error> {
    let mut streams = crate::threads::streams(ctx, thread)?.into_iter();
    let of_call = streams.find(|stream| stream.call == call);
    Ok(of_call.map(|stream| stream.watch))
}

/// The programs a call of the conversation streams from.
pub(crate) fn streams_from(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
) -> Result<Vec<ProgramId>, Error> {
    let mut from = Vec::new();
    for stream in crate::threads::streams(ctx, thread)? {
        let of_call = WATCHES.get(ctx, &stream.watch)?;
        if let Some(row) = of_call.filter(|row| row.call == call) {
            from.push(source(ctx, stream.watch, &row)?);
        }
    }
    Ok(from)
}

/// The program a watch streams from: the one it was asked of, or the one it is about to be.
fn source(ctx: &QueryCtx, watch: u64, row: &Watching) -> Result<ProgramId, Error> {
    if let Some(program) = STREAMS_FROM.get(ctx, &watch)? {
        return Ok(program);
    }
    match &row.request {
        Streamed::Egress(_) => filler::<egress_trait::Op>(ctx),
        Streamed::Run { .. } => filler::<runner_trait::Op>(ctx),
        Streamed::Tool(_) => filler::<workspace_trait::Op>(ctx),
    }
}

fn streamed_op(row: &Watching, watch: u64) -> Vec<u8> {
    let deliver = heard_as(watch);
    match &row.request {
        Streamed::Egress(request) => {
            let asked = request.clone().delivered(Delivery::Events { deliver });
            Sealed::of::<egress_trait::Op>(&egress_trait::Op::Request(asked)).bytes()
        }
        Streamed::Run { job, labels, keep } => {
            let run = runner_trait::Run {
                job: job.clone(),
                labels: labels.clone(),
                keep: keep.clone(),
                deliver,
            };
            Sealed::of::<runner_trait::Op>(&runner_trait::Op::Run(run)).bytes()
        }
        Streamed::Tool(asked) => {
            let call = workspace_trait::Call {
                as_agent: Some(crate::as_agent(row.thread, &row.call)),
                ..asked.clone().delivered(Delivery::Events { deliver })
            };
            Sealed::of::<workspace_trait::Op>(&workspace_trait::Op::Call(call)).bytes()
        }
    }
}

pub(crate) async fn watch(ctx: Ctx, watch: u64) -> Result<(), Error> {
    if !crate::own_runs::is_one(&ctx) {
        return Err(unauthorized("a watch opens only as harness's own run"));
    }
    let Some(row) = WATCHES.get(&ctx, &watch)? else {
        return Ok(());
    };
    let row = crate::retired::with_kept_body(&ctx, watch, row)?;
    let program = match source(&ctx, watch, &row) {
        Ok(program) => program,
        Err(error) => {
            let why = refusal(&error);
            return ended(&ctx, watch, &row, CallSaid::NotStarted { why }).await;
        }
    };
    STREAMS_FROM.put(&ctx, &watch, &program);
    called_again(&ctx, row.thread, watch);
    let started = ctx.env().time;
    let running_on = row.request.place(&program);
    let op = streamed_op(&row, watch);
    let refused = crate::whole_turns::refuses(&ctx, row.agent, Some(row.thread), &program, &op);
    if let Err(error) = refused {
        let why = refusal(&error);
        return ended(&ctx, watch, &row, CallSaid::NotStarted { why }).await;
    }
    let answered = ctx.call_raw_as(row.agent, program, op).await;
    if let Streamed::Egress(request) = &row.request {
        let heard = answered.as_deref();
        crate::usage::egress::called(&ctx, row.thread, &row.call, request, started, heard)?;
    }
    let said = unheard(answered, running_on);
    ended(&ctx, watch, &row, said).await
}

pub(crate) async fn unran(ctx: &Ctx, watch: u64, why: String) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Ok(());
    };
    let running_on = row.request.place(&source(ctx, watch, &row)?);
    let said = CallSaid::BrokeOff { why, running_on };
    ended(ctx, watch, &row, said).await
}

pub(crate) async fn rejoined(ctx: &Ctx, watch: u64) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Ok(());
    };
    let program = source(ctx, watch, &row)?;
    let running_on = row.request.place(&program);
    called_again(ctx, row.thread, watch);
    let deliver = heard_as(watch);
    let rejoining = pending_trait::rejoining(Delivery::Events { deliver });
    let answered = ctx.call_raw_as(row.agent, program, rejoining.bytes()).await;
    let said = match answered {
        Err(error) if error.code == code::NOT_FOUND => CallSaid::Cut { running_on },
        answered => unheard(answered, running_on),
    };
    ended(ctx, watch, &row, said).await
}

fn closed(ctx: &ExecCtx, watch: u64) {
    WATCHES.remove(ctx, &watch);
    STREAMS_FROM.remove(ctx, &watch);
}

async fn ended(ctx: &Ctx, watch: u64, row: &Watching, said: CallSaid) -> Result<(), Error> {
    crate::resume::unlistened(ctx, row.thread, watch)?;
    if !WATCHES.has(ctx, &watch) {
        return Ok(());
    }
    closed(ctx, watch);
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    over(ctx, row, said, true, None).await
}

pub(crate) async fn let_go(ctx: &Ctx, watch: u64) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Err(not_found(format!("no stream is watched as {watch}")));
    };
    crate::let_go::may(ctx, row.agent, Some(row.thread))?;
    crate::let_go::asks_of(ctx, row.thread, &row.call).await?;
    let program = source(ctx, watch, &row)?;
    let running_on = row.request.place(&program);
    let deliver = heard_as(watch);
    let withdrawal = pending_trait::withdrawal(Delivery::Events { deliver });
    let by = crate::agents::sender_words(ctx);
    WATCHES.remove(ctx, &watch);
    let ended = ctx
        .call_raw_as(row.agent, program, withdrawal.bytes())
        .await;
    if let Err(error) = ended
        && error.code != code::NOT_FOUND
    {
        WATCHES.put(ctx, &watch, &row);
        return Err(error);
    }
    STREAMS_FROM.remove(ctx, &watch);
    let why = format!("{by} ended it by LetGo");
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    crate::resume::unlistened(ctx, row.thread, watch)?;
    over(
        ctx,
        &row,
        CallSaid::BrokeOff { why, running_on },
        true,
        None,
    )
    .await
}

fn unheard(answered: Result<Vec<u8>, Error>, running_on: String) -> CallSaid {
    let output = match answered {
        Ok(output) => output,
        Err(error) => {
            let why = refusal(&error);
            return CallSaid::BrokeOff { why, running_on };
        }
    };
    match abi::decode::<http::Response>(&output) {
        Ok(response) if response.body.is_empty() => CallSaid::ClosedEarly {
            status: response.status,
            running_on,
        },
        Ok(response) => CallSaid::EndedUnsaid {
            status: response.status,
            body: String::from_utf8_lossy(&response.body).into_owned(),
        },
        Err(fault) => CallSaid::NotHttp {
            fault: fault.sentence,
        },
    }
}

pub(crate) async fn heard(ctx: &Ctx, watch: u64, event: Event) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Ok(());
    };
    let streams = source(ctx, watch, &row)?;
    let from_it = ctx.sent_by_program(&streams)?;
    if !from_it {
        return Err(unauthorized(format!(
            "only {streams}, which this watch streams from, hands it its events"
        )));
    }
    if let Some(said) = tools::file::noted(&event.data) {
        let said = said.to_string();
        return woken(ctx, &row, CallSaid::Notes { said }).await;
    }
    let Some(tools::file::End { said, refused }) = tools::file::heard(&event.data) else {
        return Ok(());
    };
    closed(ctx, watch);
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    crate::resume::unlistened(ctx, row.thread, watch)?;
    let why = crate::stream_ends::heard(&row.request, &said, refused);
    let said = said.to_string();
    over(ctx, &row, CallSaid::Ended { said }, refused, Some(why)).await
}

/// Hands how a call's stream ended to the gather that waits for it, or tells it as a message.
async fn over(
    ctx: &Ctx,
    row: &Watching,
    said: CallSaid,
    failed: bool,
    end: Option<Option<String>>,
) -> Result<(), Error> {
    let result = match &said {
        CallSaid::Ended { said } => said.clone(),
        _ => {
            let notice = notice(row, said.clone());
            Body::Harness { notice }.text()
        }
    };
    let ended =
        crate::gather::stream_ended(ctx, row.thread, &row.call, result, failed, end.as_ref())
            .await?;
    let Some(settled) = ended else {
        if let Some(why) = end {
            crate::stream_ends::ENDS.put(ctx, &(row.thread, row.call.clone(), 0), &why);
        }
        return woken(ctx, row, said).await;
    };
    if settled.carry_on {
        crate::own_runs::go_on(ctx, row.thread).await;
    }
    Ok(())
}

async fn woken(ctx: &Ctx, row: &Watching, said: CallSaid) -> Result<(), Error> {
    tell(ctx, row.agent, Some(row.thread), notice(row, said)).await
}

fn notice(row: &Watching, said: CallSaid) -> HarnessNotice {
    HarnessNotice::Call {
        tool: row.tool.clone(),
        call: row.call.clone(),
        about: row.about.clone(),
        said,
    }
}
