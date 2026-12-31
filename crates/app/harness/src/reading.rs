//! What harness reads for an agent, each query naming the agent: chat and conversations by the `As`
//! they take from harness, any program in an envelope where its schema declares it reads one. A read
//! tool's call runs off the block path, its result a blob each request sends as one of its parts.
use ::program::{AccountNumber, BlobId, Error, QueryCtx, invalid, not_found};
use harness_contract::SearchPart;
pub(crate) use harness_contract::{quoted, unescaped};

use serde_json::{Value, json};

use crate::schema::Interface;
use crate::state::{CALLS, THREADS};
use crate::{Body, CallRow};

use crate::tools::{self, Seat};

fn call_of(ctx: &QueryCtx, thread: u64, call: &str) -> Result<CallRow, Error> {
    CALLS
        .get(ctx, &(thread, call.to_owned()))?
        .ok_or_else(|| not_found(format!("conversation {thread} has no call {call}")))
}

fn seat_of<'c>(ctx: &QueryCtx, thread: u64, call: &'c str) -> Result<Seat<'c>, Error> {
    let owner = THREADS
        .get(ctx, &thread)?
        .ok_or_else(|| not_found(format!("there is no conversation {thread}")))?;
    Ok(Seat {
        thread,
        agent: owner.agent,
        call,
    })
}

fn input_of(row: &CallRow, call: &str) -> Result<Value, Error> {
    serde_json::from_str(&row.input)
        .map_err(|_| invalid(format!("call {call}'s input is no longer kept")))
}

/// What one program finds for a call of `network_search`, as the search takes it.
pub(crate) fn searched(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
    program: &str,
    part: SearchPart,
) -> Result<Vec<u8>, Error> {
    let row = call_of(ctx, thread, call)?;
    if row.tool != <tools::search::Search as tools::Tool>::NAME {
        return Err(invalid(format!("{} searches no program", row.tool)));
    }
    let seat = seat_of(ctx, thread, call)?;
    let finds = tools::search::read(ctx, &seat, input_of(&row, call)?, program, part)?;
    Ok(finds.to_string().into_bytes())
}

pub(crate) fn answer(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Vec<u8>, Error> {
    let row = call_of(ctx, thread, call)?;
    let seat = seat_of(ctx, thread, call)?;
    if row.tool == <tools::gather::Gather as tools::Tool>::NAME {
        let value = crate::gather::answer(ctx, thread, call)?;
        return Ok(escaped(&value.to_string()).into_bytes());
    }
    let input = input_of(&row, call)?;
    let unread = || invalid(format!("{} is not a read tool", row.tool));
    let value = match tools::resolve(ctx, seat.agent, &row.tool).map_err(invalid)? {
        Some(tools::Resolved::Native(entry)) => match entry.act {
            tools::Act::Read(read) => read(ctx, &seat, input)?,
            tools::Act::Run(_) => return Err(unread()),
        },
        Some(tools::Resolved::File(file)) if file.reads() => {
            tools::file::answer(ctx, &seat, *file, input)?
        }
        Some(tools::Resolved::File(_)) | None => return Err(unread()),
    };
    Ok(escaped(&value.to_string()).into_bytes())
}

fn escaped(text: &str) -> String {
    let quoted = json!(text).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

pub(crate) fn spliceable(ctx: &QueryCtx, blob: &BlobId) -> Result<(), String> {
    let held = ctx
        .blob_get(*blob)
        .ok_or_else(|| "is not held".to_owned())?;
    quoted(&held.body).map(|_| ()).map_err(|error| {
        let column = match error.line() {
            1 => error.column().saturating_sub(1),
            _ => error.column(),
        };
        format!(
            "is not JSON string text at line {} column {column} of it",
            error.line()
        )
    })
}

pub(crate) fn left_out(blob: &BlobId, why: &str) -> String {
    let hex = abi::hex(blob.digest());
    escaped(&format!("(request part {hex} left out: it {why})"))
}

/// What a read answered, while its blob is held.
pub(crate) fn held(ctx: &QueryCtx, blob: &BlobId) -> Option<String> {
    ctx.blob_get(*blob).and_then(|held| unescaped(&held.body))
}

pub(crate) fn text(ctx: &QueryCtx, body: &Body) -> String {
    let Body::Read {
        call,
        tool,
        blob,
        at,
        ..
    } = body
    else {
        let named_now = crate::timelines::body_now(ctx, body);
        return named_now.as_ref().unwrap_or(body).text();
    };
    match held(ctx, blob) {
        Some(text) => Body::arrived(call, tool, "", &format!("read at h{at}: {text}"), false),
        None => body.text(),
    }
}

pub(crate) fn placeholder(blob: &BlobId) -> String {
    format!("\u{1}{}\u{1}", abi::hex(blob.digest()))
}

pub(crate) fn shown(at: u64, blob: &BlobId) -> String {
    format!("read at h{at}: {}", placeholder(blob))
}

pub(crate) fn mark(blob: &BlobId) -> String {
    escaped(&placeholder(blob))
}

pub(crate) fn raw_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: String,
    interface: &Interface,
    payload: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    if ctx.same_program(&program, &ctx.env().program)? {
        return answered_here(ctx, agent, &payload);
    }
    let asked = asked_as(agent, interface, payload);
    crate::readers::read(ctx, agent, &program, |ctx| {
        ctx.query_raw(program.clone(), asked)
    })
}

/// A query as the program of `interface` takes it for the agent. The interface is the caller's, who
/// read it to write the query: a program's whole schema is dear to read, and one search asks many.
pub(crate) fn asked_as(agent: AccountNumber, interface: &Interface, payload: Vec<u8>) -> Vec<u8> {
    match ::program::schema::reads_for(&interface.schema) {
        true => ::program::reads_for(agent, payload),
        false => payload,
    }
}

pub(crate) fn replied(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
    reply: BlobId,
) -> Result<Vec<u8>, Error> {
    let row = call_of(ctx, thread, call)?;
    let queried = tools::interface::queried(ctx, &row.tool, &row.input)
        .ok_or_else(|| invalid(format!("call {call} asks no other program a query")))?;
    let held = ctx.blob_get(reply).ok_or_else(|| {
        let blob = abi::hex(reply.digest());
        not_found(format!(
            "the reply to call {call}, blob {blob}, is not held"
        ))
    })?;
    let value = tools::interface::replied(ctx, &queried, &held.body)?;
    Ok(escaped(&value.to_string()).into_bytes())
}

fn answered_here(ctx: &QueryCtx, agent: AccountNumber, payload: &[u8]) -> Result<Vec<u8>, Error> {
    match abi::decode::<crate::Query>(payload).map_err(::program::kernel::error_from)? {
        crate::Query::Tool { .. } | crate::Query::Replied { .. } => Err(invalid(
            "a tool call's answer is read by the conversation that made it, not from inside another tool call",
        )),
        crate::Query::Look { .. } => Err(invalid(
            "a picture is read for the request that shows it, not from inside a tool call",
        )),
        crate::Query::Searched { .. } => Err(invalid(
            "a search's answer is read by the call that made it, not from inside another tool call",
        )),
        crate::Query::CommandReads { .. } => Err(invalid(
            "a command's query is read for the node it runs on, not from inside another read",
        )),
        query => {
            let sight = crate::sight::Sight::of_account(ctx, agent);
            crate::Harness::answer_to(ctx, &sight, query)
        }
    }
}
