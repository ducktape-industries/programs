//! Tool calls that wake their conversation later: a tool file whose last step streams
//! (`Run::Streamed`) is answered at once, harness's own scheduled run (`Op::Watch`) sends the
//! stream's request, each event is `Op::Heard`, and the conversation hears each note and the end.
use ::program::within::{Sealed, filler};
use ::program::{Cause, Ctx, Error, ExecCtx, ProgramId, QueryCtx, code, not_found, unauthorized};
use abi::role::halo::http;
use pending_trait::{Delivery, Event};
use serde_json::{Value, json};

use crate::bookings::tell;
use crate::calls::refusal;
use crate::public_activity::Does;
use crate::state::{STREAMS_FROM, Streamed, WATCH_COUNT, WATCHES, Watching};
use crate::threads::{Streaming, called_again, listen};
use crate::{CallSaid, HarnessNotice, OwnRun, ThreadRow, heard_as, tools};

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
        "wakes": "this conversation gets a message for each note the stream sends, then one when it ends",
    }))
}

pub(crate) fn streams(ctx: &QueryCtx, thread: u64, call: &str) -> Result<bool, Error> {
    let mut streams = crate::threads::streams(ctx, thread)?.into_iter();
    Ok(streams.any(|stream| stream.call == call))
}

/// The program a watch streams from: the one it was asked of, or the one it is about to be.
fn source(ctx: &QueryCtx, watch: u64, row: &Watching) -> Result<ProgramId, Error> {
    if let Some(program) = STREAMS_FROM.get(ctx, &watch)? {
        return Ok(program);
    }
    match &row.request {
        Streamed::Egress(_) => filler::<egress_trait::Op>(ctx),
        Streamed::Run { .. } => filler::<runner_trait::Op>(ctx),
        Streamed::Routed { .. } | Streamed::RoutedTo { .. } => Ok(workspace::PROGRAM.to_owned()),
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
        Streamed::Routed { want, call } => {
            let machine = crate::carried::Machine {
                node: None,
                want: want.clone(),
            };
            routed_op(row, machine, call, deliver)
        }
        Streamed::RoutedTo { node, want, call } => {
            let machine = crate::carried::Machine {
                node: node.clone(),
                want: want.clone(),
            };
            routed_op(row, machine, call, deliver)
        }
    }
}

fn routed_op(
    row: &Watching,
    machine: crate::carried::Machine,
    call: &workspace::ToolCall,
    deliver: Vec<u8>,
) -> Vec<u8> {
    let delivery = Delivery::Events { deliver };
    let under = Some((row.thread, row.call.as_str()));
    let op = crate::carried::routed(machine, call.clone(), delivery, None, under);
    abi::encode(&op)
}

pub(crate) async fn watch(ctx: Ctx, watch: u64) -> Result<(), Error> {
    let env = ctx.env();
    let scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let by_harness = env
        .sending_program()
        .is_ok_and(|program| program == env.program);
    if !(scheduled && by_harness) {
        return Err(unauthorized(
            "a watch opens only as harness's own scheduled run",
        ));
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
    woken(ctx, row, said).await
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
    woken(ctx, &row, CallSaid::BrokeOff { why, running_on }).await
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
    let Some(said) = tools::file::heard(&event.data) else {
        return Ok(());
    };
    closed(ctx, watch);
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    crate::resume::unlistened(ctx, row.thread, watch)?;
    let said = said.to_string();
    woken(ctx, &row, CallSaid::Ended { said }).await
}

async fn woken(ctx: &Ctx, row: &Watching, said: CallSaid) -> Result<(), Error> {
    let notice = HarnessNotice::Call {
        tool: row.tool.clone(),
        call: row.call.clone(),
        about: row.about.clone(),
        said,
    };
    tell(ctx, row.agent, Some(row.thread), notice).await
}
