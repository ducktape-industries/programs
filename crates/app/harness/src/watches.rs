//! Tool calls that wake their conversation later: a tool file whose last step streams
//! (`Run::Streamed`) is answered at once, harness's own scheduled run (`Op::Watch`) sends the
//! stream's request, each event is `Op::Heard`, and the conversation hears each note and the end.
use ::program::{Cause, Ctx, Error, ExecCtx, QueryCtx, code, not_found, unauthorized};
use egress_contract::{self as egress, http};
use model_contract::Event;
use serde_json::{Value, json};

use crate::bookings::tell;
use crate::calls::refusal;
use crate::public_activity::Does;
use crate::state::{ACTIVITY_STREAMS, STREAMING, Streamed, WATCH_COUNT, WATCHES, Watching};
use crate::turns::bound;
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
    let sent_at = ctx.env().height.saturating_add(1);
    crate::resume::listening(ctx, thread.id, watch, sent_at);
    ACTIVITY_STREAMS.put(ctx, &(thread.id, watch), does);
    Ok(json!({
        "streaming": true,
        "watch": watch,
        "about": about,
        "wakes": "this conversation gets a message for each note the stream sends, then one when it ends",
    }))
}

pub(crate) fn streams(ctx: &QueryCtx, thread: u64, call: &str) -> Result<bool, Error> {
    for ((_, watch), _) in STREAMING.scan(ctx, STREAMING.prefix_of(&thread))? {
        if WATCHES
            .get(ctx, &watch)?
            .is_some_and(|row| row.call == call)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn streamed_op(ctx: &ExecCtx, row: &Watching, watch: u64) -> Result<(String, Vec<u8>), Error> {
    let deliver = heard_as(watch);
    match &row.request {
        Streamed::Egress(request) => {
            let op = egress::Op::Request {
                request: request.clone(),
                delivery: egress::Delivery::Events { deliver },
                wait: None,
            };
            Ok((bound(ctx)?, abi::encode(&op)))
        }
        Streamed::Routed { want, call } => {
            let machine = crate::carried::Machine {
                node: None,
                want: want.clone(),
            };
            Ok(routed_op(row, machine, call, deliver))
        }
        Streamed::RoutedTo { node, want, call } => {
            let machine = crate::carried::Machine {
                node: node.clone(),
                want: want.clone(),
            };
            Ok(routed_op(row, machine, call, deliver))
        }
        Streamed::Compute {
            body, want, keep, ..
        } => {
            let op = compute::Op::Run {
                body: body.clone(),
                want: want.clone(),
                every: 0,
                keep: keep.clone(),
                deliver,
                wait: None,
                unclaimed: None,
            };
            Ok((compute::PROGRAM.to_owned(), abi::encode(&op)))
        }
    }
}

fn routed_op(
    row: &Watching,
    machine: crate::carried::Machine,
    call: &workspace::ToolCall,
    deliver: Vec<u8>,
) -> (String, Vec<u8>) {
    let delivery = workspace::Delivery::Events { deliver };
    let op = crate::carried::routed(machine, call.clone(), delivery, row.thread, &row.call);
    (workspace::PROGRAM.to_owned(), abi::encode(&op))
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
    let (target, op) = match streamed_op(&ctx, &row, watch) {
        Ok(sent) => sent,
        Err(error) => {
            let why = refusal(&error);
            return ended(&ctx, watch, &row, CallSaid::NotStarted { why }).await;
        }
    };
    crate::resume::listening(&ctx, row.thread, watch, ctx.env().height);
    let started = ctx.env().time;
    let answered = ctx.call_raw_as(row.agent, target, op).await;
    if let Streamed::Egress(request) = &row.request {
        let heard = answered.as_deref();
        crate::usage::egress::called(&ctx, row.thread, &row.call, request, started, heard)?;
    }
    let said = unheard(answered, row.request.place());
    ended(&ctx, watch, &row, said).await
}

pub(crate) async fn unran(ctx: &Ctx, watch: u64, why: String) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Ok(());
    };
    let running_on = row.request.place();
    let said = CallSaid::BrokeOff { why, running_on };
    ended(ctx, watch, &row, said).await
}

pub(crate) async fn rejoined(ctx: &Ctx, watch: u64) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Ok(());
    };
    let deliver = heard_as(watch);
    let (target, op) = match &row.request {
        Streamed::Egress(_) => {
            let delivery = egress::Delivery::Events { deliver };
            (bound(ctx)?, abi::encode(&egress::Op::Rejoin { delivery }))
        }
        Streamed::Routed { .. } | Streamed::RoutedTo { .. } => {
            let delivery = workspace::Delivery::Events { deliver };
            let op = workspace::Op::Rejoin { delivery };
            (workspace::PROGRAM.to_owned(), abi::encode(&op))
        }
        Streamed::Compute { .. } => return Ok(()),
    };
    crate::resume::listening(ctx, row.thread, watch, ctx.env().height);
    let answered = ctx.call_raw_as(row.agent, target, op).await;
    let running_on = row.request.place();
    let said = match answered {
        Err(error) if error.code == code::NOT_FOUND => CallSaid::Cut { running_on },
        answered => unheard(answered, running_on),
    };
    ended(ctx, watch, &row, said).await
}

async fn ended(ctx: &Ctx, watch: u64, row: &Watching, said: CallSaid) -> Result<(), Error> {
    crate::resume::unlistened(ctx, row.thread, watch)?;
    if !WATCHES.has(ctx, &watch) {
        return Ok(());
    }
    WATCHES.remove(ctx, &watch);
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    woken(ctx, row, said).await
}

pub(crate) async fn let_go(ctx: &Ctx, watch: u64) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Err(not_found(format!("no stream is watched as {watch}")));
    };
    crate::let_go::may(ctx, row.agent, Some(row.thread))?;
    crate::let_go::asks_of(ctx, row.thread, &row.call).await?;
    let deliver = heard_as(watch);
    let withdrawal = match &row.request {
        Streamed::Egress(_) => {
            let delivery = egress::Delivery::Events { deliver };
            let op = egress::Op::Withdraw { delivery };
            Some((bound(ctx)?, abi::encode(&op)))
        }
        Streamed::Routed { .. } | Streamed::RoutedTo { .. } => {
            let delivery = workspace::Delivery::Events { deliver };
            let op = workspace::Op::Withdraw { delivery };
            Some((workspace::PROGRAM.to_owned(), abi::encode(&op)))
        }
        Streamed::Compute { .. } => None,
    };
    let by = crate::agents::sender_words(ctx);
    WATCHES.remove(ctx, &watch);
    let why = match withdrawal {
        None => format!("{by} let it go by LetGo; the run goes on until compute's Cancel ends it"),
        Some((target, op)) => match ctx.call_raw_as(row.agent, target, op).await {
            Err(error) if error.code != code::NOT_FOUND => {
                WATCHES.put(ctx, &watch, &row);
                return Err(error);
            }
            Ok(_) | Err(_) => format!("{by} ended it by LetGo"),
        },
    };
    let running_on = row.request.place();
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
    let streams = match &row.request {
        Streamed::Egress(_) => bound(ctx)?,
        Streamed::Routed { .. } | Streamed::RoutedTo { .. } => workspace::PROGRAM.to_owned(),
        Streamed::Compute { .. } => compute::PROGRAM.to_owned(),
    };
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
    WATCHES.remove(ctx, &watch);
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
