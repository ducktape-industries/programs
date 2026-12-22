//! What harness reads for an agent: chat inside chat's `As` naming the agent, and a read
//! tool's call run off the block path, whose result the member the epoch assigns puts as a
//! blob that the recording frame names and each request sends as one of its parts.
use ::program::{AccountNumber, BlobId, Error, QueryCtx, invalid, not_found};
pub(crate) use harness_contract::{quoted, unescaped};

use serde_json::{Value, json};

use crate::Body;
use crate::state::{CALLS, THREADS};

use crate::tools::{self, Seat};

pub(crate) fn answer(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Vec<u8>, Error> {
    let row = CALLS
        .get(ctx, &(thread, call.to_owned()))?
        .ok_or_else(|| not_found(format!("conversation {thread} has no call {call}")))?;
    let owner = THREADS
        .get(ctx, &thread)?
        .ok_or_else(|| not_found(format!("there is no conversation {thread}")))?;
    if row.tool == <tools::gather::Gather as tools::Tool>::NAME {
        let value = crate::gather::answer(ctx, thread, call)?;
        return Ok(escaped(&value.to_string()).into_bytes());
    }
    let input: Value = serde_json::from_str(&row.input)
        .map_err(|_| invalid(format!("call {call}'s input is no longer kept")))?;
    let seat = Seat {
        thread,
        agent: owner.agent,
        call,
        shown: None,
    };
    let unread = || invalid(format!("{} is not a read tool", row.tool));
    let value = match tools::resolve(ctx, owner.agent, &row.tool).map_err(invalid)? {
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

pub(crate) fn text(ctx: &QueryCtx, body: &Body) -> String {
    let Body::Read {
        call,
        tool,
        blob,
        at,
        ..
    } = body
    else {
        return body.text();
    };
    match ctx.blob_get(*blob).and_then(|held| unescaped(&held.body)) {
        Some(text) => Body::arrived(call, tool, &format!("read at h{at}: {text}"), false),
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

pub(crate) fn chat_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    query: &chat_contract::Query,
) -> Result<chat_contract::Reply, Error> {
    let asked = as_agent(agent, abi::encode(query));
    crate::readers::query(ctx, agent, chat_contract::PROGRAM, &asked)
}

pub(crate) fn said_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    query: &conversations_contract::Query,
) -> Result<conversations_contract::Reply, Error> {
    let asked = conversations_contract::Query::As {
        reader: conversations_contract::Principal::Account(agent),
        query: abi::encode(query),
    };
    let reply = crate::readers::query(ctx, agent, conversations_contract::PROGRAM, &asked)?;
    crate::place_names::reply(ctx, reply)
}

pub(crate) fn message_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: conversations_contract::Resource,
    seq: u64,
) -> Option<conversations_contract::MsgRow> {
    let asked = conversations_contract::Query::Quotes {
        sources: vec![(resource, seq)],
        page: store::PageRequest::first(1),
    };
    match said_for(ctx, agent, &asked) {
        Ok(conversations_contract::Reply::Quoted(found)) => {
            found.items.into_iter().find_map(|(_, row)| row)
        }
        _ => None,
    }
}

pub(crate) fn raw_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: String,
    payload: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    if ctx.same_program(&program, &ctx.env().program)? {
        return answered_here(ctx, &payload);
    }
    let asked = asked_as(ctx, agent, &program, payload)?;
    crate::readers::read(ctx, agent, &program, |ctx| {
        ctx.query_raw(program.clone(), asked)
    })
}

pub(crate) fn asked_as(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: &str,
    payload: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    if ctx.same_program(program, conversations_contract::PROGRAM)? {
        let reader = conversations_contract::Principal::Account(agent);
        return Ok(abi::encode(&conversations_contract::Query::As {
            reader,
            query: payload,
        }));
    }
    let asks_chat = ctx.same_program(program, chat_contract::PROGRAM)?;
    Ok(match asks_chat {
        true => abi::encode(&as_agent(agent, payload)),
        false => payload,
    })
}

pub(crate) fn replied(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
    reply: BlobId,
) -> Result<Vec<u8>, Error> {
    let row = CALLS
        .get(ctx, &(thread, call.to_owned()))?
        .ok_or_else(|| not_found(format!("conversation {thread} has no call {call}")))?;
    let queried = tools::interface::queried(ctx, &row.tool, &row.input)
        .ok_or_else(|| invalid(format!("call {call} asks no other program a query")))?;
    let held = ctx.blob_get(reply).ok_or_else(|| {
        let blob = abi::hex(reply.digest());
        not_found(format!(
            "the reply to call {call}, blob {blob}, is not held"
        ))
    })?;
    let value = tools::interface::replied(ctx, &queried.program, &held.body)?;
    Ok(escaped(&value.to_string()).into_bytes())
}

fn answered_here(ctx: &QueryCtx, payload: &[u8]) -> Result<Vec<u8>, Error> {
    match abi::decode::<crate::Query>(payload).map_err(::program::kernel::error_from)? {
        crate::Query::Tool { .. } | crate::Query::Replied { .. } => Err(invalid(
            "a tool call's answer is read by the conversation that made it, not from inside another tool call",
        )),
        crate::Query::Look { .. } => Err(invalid(
            "a picture is read for the request that shows it, not from inside a tool call",
        )),
        query => <crate::Harness as ::program::Program>::answer(ctx, query),
    }
}

fn as_agent(agent: AccountNumber, query: Vec<u8>) -> chat_contract::Query {
    chat_contract::Query::As {
        reader: chat_contract::Principal::Account(agent),
        query,
    }
}
