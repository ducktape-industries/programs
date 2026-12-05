//! Tool calls that wake their conversation later: a tool file whose last step streams (`Run::Paced`)
//! is answered at once, harness's own scheduled run (`Op::Watch`) sends the stream's request at a
//! heartbeat it measures, each event is `Op::Heard`, and the conversation hears each note and the end.
use ::program::{Cause, Ctx, Error, ExecCtx, HashKind, unauthorized};
use egress_contract::{self as egress, DEFAULT_WAIT, http};
use model::Event;
use scheduler_contract::Schedule as _;
use serde_json::{Value, json};

use crate::bookings::tell;
use crate::calls::refusal;
use crate::state::{
    CLOCK, Clock, HEARTBEATS, Heartbeat, Streamed, Tick, WATCH_COUNT, WATCHES, Watching,
};
use crate::turns::bound;
use crate::{Op, PART, ThreadRow, heard_as, tools};

fn alive_every(ctx: &ExecCtx, opened: Tick) -> Result<Option<u64>, String> {
    let clock = clock(ctx, opened).map_err(|error| refusal(&error))?;
    let spanned = opened.height.saturating_sub(clock.older.height);
    if spanned == 0 {
        return Ok(None);
    }
    let steady = opened.time.saturating_sub(clock.older.time) / spanned;
    let env = ctx.env();
    let blocks = env.height.saturating_sub(opened.height).max(1);
    let block_ms = (env.time.saturating_sub(opened.time) / blocks).min(steady);
    let lasts = DEFAULT_WAIT.saturating_mul(block_ms);
    if lasts < 2000 {
        return Err(format!(
            "a request lasts {lasts} ms ({DEFAULT_WAIT} blocks of {block_ms} ms), under the 2 s two whole-second beats need"
        ));
    }
    Ok(Some(lasts / 2 / 1000))
}

fn clock(ctx: &ExecCtx, opened: Tick) -> Result<Clock, Error> {
    let env = ctx.env();
    let now = Tick {
        height: env.height,
        time: env.time,
    };
    let clock = match CLOCK.get(ctx)? {
        None => Clock {
            older: opened,
            newer: now,
        },
        Some(clock) if now.height.saturating_sub(clock.newer.height) >= DEFAULT_WAIT => Clock {
            older: clock.newer,
            newer: now,
        },
        Some(clock) => return Ok(clock),
    };
    CLOCK.put(ctx, &clock);
    Ok(clock)
}

pub(crate) async fn open(
    ctx: &Ctx,
    thread: &ThreadRow,
    call: &str,
    tool: &str,
    request: Streamed,
    about: String,
) -> Result<Value, Error> {
    let watch = WATCH_COUNT.get(ctx)?.unwrap_or(0) + 1;
    let next = ctx.env().height.saturating_add(1);
    let me = ctx.env().program.clone();
    ctx.schedule(next, me, &Op::Watch { watch }).await?;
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
    Ok(json!({
        "streaming": true,
        "watch": watch,
        "about": about,
        "wakes": "this conversation gets a message for each note the stream sends, then one when it ends",
    }))
}

pub(crate) async fn open_paced(
    ctx: &Ctx,
    thread: &ThreadRow,
    call: &str,
    tool: &str,
    request: Streamed,
    body: Option<String>,
    about: String,
) -> Result<Value, Error> {
    let opened = open(ctx, thread, call, tool, request, about).await?;
    let watch = WATCH_COUNT.get(ctx)?.unwrap_or(0);
    let beat = Heartbeat {
        height: ctx.env().height,
        time: ctx.env().time,
        body,
    };
    HEARTBEATS.put(ctx, &watch, &beat);
    Ok(opened)
}

fn paced(ctx: &ExecCtx, row: &Watching, beat: &Heartbeat) -> Result<Option<Streamed>, String> {
    let opened = Tick {
        height: beat.height,
        time: beat.time,
    };
    let Some(every) = alive_every(ctx, opened)? else {
        return Ok(None);
    };
    let (service, head) = match &row.request {
        Streamed::Workspace { node, call } => {
            let call = workspace::Call {
                every: Some(every),
                ..call.clone()
            };
            let node = node.clone();
            return Ok(Some(Streamed::Workspace { node, call }));
        }
        Streamed::Routed { want, call } => {
            let call = workspace::Call {
                every: Some(every),
                ..call.clone()
            };
            let want = want.clone();
            return Ok(Some(Streamed::Routed { want, call }));
        }
        Streamed::Compute {
            body, want, keep, ..
        } => {
            return Ok(Some(Streamed::Compute {
                body: body.clone(),
                want: want.clone(),
                keep: keep.clone(),
                every: Some(every),
            }));
        }
        Streamed::Egress(egress::Request::Http { service, head, .. }) => (service, head),
        Streamed::Egress(_) => return Err("a paced stream is an HTTP request".to_owned()),
    };
    let mut head = head.clone();
    head.headers.push(("every".to_owned(), every.to_string()));
    let body = match &beat.body {
        Some(text) => {
            let held = tools::held_for(row.thread, &row.call);
            let part = ctx.blob_put_on(HashKind::Sha256, PART, text.clone().into_bytes(), held);
            vec![part.map_err(|error| refusal(&error))?]
        }
        None => Vec::new(),
    };
    Ok(Some(Streamed::Egress(egress::Request::Http {
        service: service.clone(),
        head,
        body,
    })))
}

fn streamed_op(ctx: &ExecCtx, request: &Streamed, watch: u64) -> Result<(String, Vec<u8>), Error> {
    let deliver = heard_as(watch);
    match request {
        Streamed::Egress(request) => {
            let op = egress::Op::Request {
                request: request.clone(),
                delivery: egress::Delivery::Events { deliver },
                wait: None,
            };
            Ok((bound(ctx)?, abi::encode(&op)))
        }
        Streamed::Workspace { node, call } => {
            let op = workspace::Op::Call {
                node: node.clone(),
                call: call.clone(),
                delivery: workspace::Delivery::Events { deliver },
                wait: None,
            };
            Ok((workspace::PROGRAM.to_owned(), abi::encode(&op)))
        }
        Streamed::Routed { want, call } => {
            let op = workspace::Op::Route {
                want: want.clone(),
                call: call.clone(),
                delivery: workspace::Delivery::Events { deliver },
                wait: None,
            };
            Ok((workspace::PROGRAM.to_owned(), abi::encode(&op)))
        }
        Streamed::Compute {
            body,
            want,
            keep,
            every,
        } => {
            let every = every.ok_or_else(|| {
                ::program::invalid("a compute run opens paced, with the beat its watch keeps")
            })?;
            let op = compute::Op::Run {
                body: body.clone(),
                want: want.clone(),
                every: every.saturating_mul(1000),
                keep: keep.clone(),
                deliver,
                wait: None,
                unclaimed: None,
            };
            Ok((compute::PROGRAM.to_owned(), abi::encode(&op)))
        }
    }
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
    crate::resume::listening(&ctx, row.thread, watch, &row.request).await;
    let row = match HEARTBEATS.get(&ctx, &watch)? {
        None => row,
        Some(beat) => {
            HEARTBEATS.remove(&ctx, &watch);
            match paced(&ctx, &row, &beat) {
                Ok(None) => {
                    let env = ctx.env();
                    let later = Heartbeat {
                        height: env.height,
                        time: env.time,
                        ..beat
                    };
                    HEARTBEATS.put(&ctx, &watch, &later);
                    return next_block(&ctx, row.thread, watch).await;
                }
                Ok(Some(request)) => {
                    let row = Watching { request, ..row };
                    WATCHES.put(&ctx, &watch, &row);
                    row
                }
                Err(why) => {
                    WATCHES.remove(&ctx, &watch);
                    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
                    let text = format!(
                        "{} call {} ({}) did not start: {why}",
                        row.tool, row.call, row.about
                    );
                    return woken(&ctx, &row, text).await;
                }
            }
        }
    };
    let (target, op) = streamed_op(&ctx, &row.request, watch)?;
    crate::resume::listening(&ctx, row.thread, watch, &row.request).await;
    let started = ctx.env().time;
    let answered = ctx.call_raw_as(row.agent, target, op).await;
    if let Streamed::Egress(request) = &row.request {
        crate::usage::egress::called(&ctx, row.thread, &row.call, request, started, &answered)?;
    }
    crate::resume::unlistened(&ctx, row.thread, watch);
    if !WATCHES.has(&ctx, &watch) {
        return Ok(());
    }
    WATCHES.remove(&ctx, &watch);
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    let why = unheard(answered, &lost(&row));
    let text = format!("{} call {} ({}) {why}", row.tool, row.call, row.about);
    woken(&ctx, &row, text).await
}

async fn next_block(ctx: &Ctx, thread: u64, watch: u64) -> Result<(), Error> {
    crate::resume::unlistened(ctx, thread, watch);
    let next = ctx.env().height.saturating_add(1);
    let me = ctx.env().program.clone();
    ctx.schedule(next, me, &Op::Watch { watch }).await?;
    Ok(())
}

pub(crate) fn lost(row: &Watching) -> String {
    format!(
        "this is not its result: what it ran may still be running on {}, so check there before running it again",
        row.request.place()
    )
}

fn unheard(answered: Result<Vec<u8>, Error>, lost: &str) -> String {
    let output = match answered {
        Ok(output) => output,
        Err(error) => {
            let why = refusal(&error);
            return format!("lost its stream, which broke off ({why}): {lost}");
        }
    };
    match abi::decode::<http::Response>(&output) {
        Ok(response) if response.body.is_empty() => format!(
            "lost its stream, which closed with status {} before its end event (the service \
             that streamed it stopped before the end, as a restart there does): {lost}",
            response.status
        ),
        Ok(response) => format!(
            "ended without saying how: the service answered {}: {}",
            response.status,
            String::from_utf8_lossy(&response.body)
        ),
        Err(fault) => format!(
            "ended without saying how: the answer is no HTTP response: {}",
            fault.sentence
        ),
    }
}

pub(crate) async fn heard(ctx: &Ctx, watch: u64, event: Event) -> Result<(), Error> {
    let Some(row) = WATCHES.get(ctx, &watch)? else {
        return Ok(());
    };
    let streams = match &row.request {
        Streamed::Egress(_) => bound(ctx)?,
        Streamed::Workspace { .. } | Streamed::Routed { .. } => workspace::PROGRAM.to_owned(),
        Streamed::Compute { .. } => compute::PROGRAM.to_owned(),
    };
    let from_it = ctx
        .env()
        .sending_program()
        .is_ok_and(|program| program == streams);
    if !from_it {
        return Err(unauthorized(format!(
            "only {streams}, which this watch streams from, hands it its events"
        )));
    }
    crate::resume::stream_moved(ctx, row.thread, watch)?;
    if let Some(said) = tools::file::noted(&event.data) {
        let text = format!(
            "{} call {} ({}) is still running and notes: {said}",
            row.tool, row.call, row.about
        );
        return woken(ctx, &row, text).await;
    }
    let Some(said) = tools::file::heard(&event.data) else {
        return Ok(());
    };
    WATCHES.remove(ctx, &watch);
    ctx.blob_release_lines(tools::held_for(row.thread, &row.call));
    crate::resume::unlistened(ctx, row.thread, watch);
    let text = format!(
        "{} call {} ({}) ended: {said}",
        row.tool, row.call, row.about
    );
    woken(ctx, &row, text).await
}

async fn woken(ctx: &Ctx, row: &Watching, text: String) -> Result<(), Error> {
    tell(ctx, row.agent, Some(row.thread), text).await
}
