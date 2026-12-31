//! What the stream's last event told harness, before its words go to the agent as a message or as one
//! answer of a gather. A row without a reason is a good end. No row means an older recording.
use ::program::{Error, ExecCtx, QueryCtx};
use runner_trait::{Ended, Outcome};
use serde::Deserialize;
use serde_json::Value;
use store::Map;

use crate::state::Streamed;
use crate::{Body, CallSaid, HarnessNotice};

pub(crate) const ENDS: Map<(u64, String, u64), Option<String>> = Map::new("record-stream-end/");
const WHY: usize = 1_000;

pub(crate) fn copied(ctx: &ExecCtx, from: u64, to: u64, body: &Body) -> Result<(), Error> {
    let call = match body {
        Body::Harness {
            notice:
                HarnessNotice::Call {
                    call,
                    said: CallSaid::Ended { .. },
                    ..
                },
        } => call,
        Body::Read { tool, call, .. }
        | Body::Result { tool, call, .. }
        | Body::Arrived { tool, call, .. }
            if tool == crate::gathered::GATHER =>
        {
            call
        }
        _ => return Ok(()),
    };
    let parts = ENDS.prefix_of(&(from, call.clone()));
    for ((_, call, nth), why) in ENDS.scan(ctx, parts)? {
        ENDS.put(ctx, &(to, call, nth), &why);
    }
    Ok(())
}

/// A gather within another stands as one step. Keep its first bad end there in call order.
pub(crate) fn nested(ctx: &ExecCtx, part: &(u64, String, u64), call: &str) -> Result<(), Error> {
    let parts = ENDS.prefix_of(&(part.0, call.to_owned()));
    let mut first = None;
    for (key, why) in ENDS.scan(ctx, parts)? {
        first = first.or(why);
        ENDS.remove(ctx, &key);
    }
    if first.is_some() {
        ENDS.put(ctx, part, &first);
    }
    Ok(())
}

pub(crate) fn why(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
    nth: u32,
    older: impl FnOnce() -> Option<String>,
) -> Result<Option<String>, Error> {
    let end = ENDS.get(ctx, &(thread, call.to_owned(), u64::from(nth)))?;
    Ok(end.unwrap_or_else(older))
}

pub(crate) fn heard(request: &Streamed, said: &Value, refused: bool) -> Option<String> {
    if refused {
        return Some(refusal(&said["refused"]));
    }
    match request {
        Streamed::Run { .. } => run(serde_json::from_value(said.clone()).ok()?),
        Streamed::Tool(asked) if asked.tool == "bash" => {
            command(serde_json::from_value(said.clone()).ok()?)
        }
        Streamed::Tool(_) | Streamed::Egress(_) => None,
    }
}

/// Old streams kept the refusal envelope but not the event word. Read only the recorded forms of a
/// runner or shell answer, never a query that happens to have an exit_code field.
pub(crate) fn older(text: &str) -> Option<String> {
    let end: Value = serde_json::from_str(text).ok()?;
    if let Some(why) = end.get("refused") {
        return Some(refusal(why));
    }
    if let Ok(ended) = serde_json::from_str::<Ended>(text) {
        return run(ended);
    }
    command(serde_json::from_value(end).ok()?)
}

fn refusal(why: &Value) -> String {
    let text = why["error"].as_str().or_else(|| why.as_str());
    if let Some(text) = text.map(str::trim).filter(|s| !s.is_empty()) {
        return text.chars().take(WHY).collect();
    }
    match why["status"].as_u64() {
        Some(status) => format!("HTTP {status}"),
        None => "refused".into(),
    }
}

fn run(end: Ended) -> Option<String> {
    let reason = match end.outcome {
        Outcome::Passed => return None,
        Outcome::Failed => "run failed",
        Outcome::Errored => "runner error",
        Outcome::Cancelled => "run cancelled",
    };
    let line = end.line.trim();
    let line = if line.is_empty() { reason } else { line };
    Some(excerpt(line, end.tail.as_deref()))
}

#[derive(Deserialize)]
struct Ran {
    #[serde(rename = "id")]
    _id: u64,
    #[serde(rename = "node")]
    _node: String,
    exit_code: Option<i32>,
    signal: Option<i32>,
    stdout: Option<String>,
    stderr: Option<String>,
}

fn command(end: Ran) -> Option<String> {
    let written = [end.stderr.as_deref(), end.stdout.as_deref()];
    let written = written
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty());
    if let Some(signal) = end.signal {
        return Some(excerpt(&format!("signal {signal}"), written));
    }
    let code = end.exit_code.filter(|code| *code != 0)?;
    Some(match written {
        Some(text) => excerpt("", Some(text)),
        None => format!("exit code {code}"),
    })
}

fn excerpt(line: &str, tail: Option<&str>) -> String {
    let mut why: String = line.chars().take(WHY).collect();
    let Some(tail) = tail.map(str::trim).filter(|s| !s.is_empty()) else {
        return why;
    };
    let room = WHY - why.chars().count();
    if room <= 1 {
        return why;
    }
    let join = !why.is_empty();
    if join {
        why.push('\n');
    }
    let skip = tail
        .chars()
        .count()
        .saturating_sub(room - usize::from(join));
    why.extend(tail.chars().skip(skip));
    why
}
