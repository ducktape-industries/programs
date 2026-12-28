//! An ask a workspace command made through `ducktape`, answered to the command that waits on it: an
//! op sent as the call's agent through its carry (under way where it lands unanswered), a query under
//! the reads of the program that made the call, off the block path, or a file put as the agent's blob.
//! The node puts that file's bytes in a bundle of its own, which its answer leaves to be let go.
use abi::role::halo::{AskedPut, LAND, QUERY, QueryAsk};
use contract::{CarriedAnswer, CarriedQuery, CarriedRequest, Op};
use program::Ctx;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::answer::Refused;
use crate::desktop;
use crate::hosted::{self, Shell};
use crate::in_answer::Answered;
use crate::named::Bundle;

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Asked {
    Call { program: String, op: Value },
    Query { program: String, query: Value },
    BlobPut { kind: String },
}

pub(crate) struct Asking<'a> {
    pub(crate) shell: &'a Shell,
    pub(crate) call: u64,
    pub(crate) requester: &'a str,
    pub(crate) reads: Option<&'a [u8]>,
    pub(crate) command: u64,
}

pub(crate) fn read(body: &[u8]) -> Result<Asked, String> {
    serde_json::from_slice(body).map_err(|fault| format!("the ask does not read: {fault}"))
}

pub(crate) fn answer_of(said: Result<Value, String>) -> Value {
    match said {
        Ok(value) => json!({ "answered": value }),
        Err(why) => json!({ "refused": why }),
    }
}

pub(crate) fn blob_id(blob: &abi::BlobId) -> Value {
    let digest = abi::hex(blob.digest());
    match blob {
        abi::BlobId::Sha256(_) => json!({ "sha256": digest }),
        abi::BlobId::Sha1(_) => json!({ "sha1": digest }),
    }
}

const UNDER_WAY: &str = "The op was sent, and its program answers it in a later block, which no command hears: the program that made this command's call keeps the answer (harness, in its query carried). Send the op with network_call where the answer should come to the conversation.";

fn unsaid(error: program::Error) -> String {
    Refused::of(error).error
}

pub(crate) async fn answered(
    ctx: &Ctx,
    asking: &Asking<'_>,
    ask: String,
    body: Vec<u8>,
) -> Answered {
    let mut left = None;
    let said = match read(&body) {
        Ok(asked) => said(ctx, asking, &ask, asked, &mut left).await,
        Err(why) => Err(why),
    };
    let answer = answer_of(said).to_string().into_bytes();
    let answering = asking.shell.answer(asking.command, ask, answer);
    let heard = hosted::process::<()>(ctx, &answering).await;
    Answered { heard, left }
}

async fn said(
    ctx: &Ctx,
    asking: &Asking<'_>,
    ask: &str,
    asked: Asked,
    left: &mut Option<Bundle>,
) -> Result<Value, String> {
    match asked {
        Asked::Call { program, op } => {
            let request = CarriedRequest::Op(op.to_string());
            acted(ctx, asking.call, ask, program, request).await
        }
        Asked::Query { program, query } => {
            let query = query.to_string();
            match asking.reads {
                Some(reads) => read_by_caller(ctx, asking, reads, program, query).await,
                None => {
                    let request = CarriedRequest::Query(query);
                    acted(ctx, asking.call, ask, program, request).await
                }
            }
        }
        Asked::BlobPut { kind } => put(ctx, asking, ask, kind, left).await,
    }
}

async fn read_by_caller(
    ctx: &Ctx,
    asking: &Asking<'_>,
    reads: &[u8],
    program: String,
    query: String,
) -> Result<Value, String> {
    let read = CarriedQuery {
        call: asking.call,
        program,
        query,
    };
    let asked = QueryAsk {
        program: asking.requester.to_owned(),
        query: [reads, &abi::encode(&read)].concat(),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await;
    told(&answer.map_err(unsaid)?)
}

fn told(answer: &[u8]) -> Result<Value, String> {
    let carried = abi::decode(answer).map_err(|fault| fault.sentence)?;
    match carried {
        CarriedAnswer::Answered(text) => {
            serde_json::from_str(&text).map_err(|fault| fault.to_string())
        }
        CarriedAnswer::Refused(why) => Err(why),
    }
}

async fn acted(
    ctx: &Ctx,
    call: u64,
    ask: &str,
    program: String,
    request: CarriedRequest,
) -> Result<Value, String> {
    let act = Op::Act {
        id: call,
        program,
        request,
        ask: ask.to_owned(),
    };
    let asked = (ctx.env().program.clone(), abi::encode(&act));
    let landed = ctx.call_raw(LAND, abi::encode(&asked)).await;
    let landed = landed.map_err(unsaid)?;
    match landed.is_empty() {
        true => Ok(json!({ "under_way": UNDER_WAY })),
        false => told(&landed),
    }
}

async fn put(
    ctx: &Ctx,
    asking: &Asking<'_>,
    ask: &str,
    kind: String,
    left: &mut Option<Bundle>,
) -> Result<Value, String> {
    let taking = asking
        .shell
        .put_asked(asking.command, ask.to_owned(), kind.clone());
    let put: AskedPut = (hosted::process(ctx, &taking).await).map_err(|refused| refused.error)?;
    *left = Some(Bundle {
        number: put.bundle,
        kind: kind.clone(),
    });
    let id = blob_id(&put.blob);
    let entry = json!({ "id": id, "kind": kind, "len": put.len });
    let op = json!({ "put": { "blobs": [entry] } });
    let blobs = desktop::blobs_program(ctx).await.map_err(unsaid)?;
    let request = CarriedRequest::Op(op.to_string());
    let bundle = acted(ctx, asking.call, ask, blobs, request).await?;
    Ok(json!({
        "blob": abi::hex(put.blob.digest()),
        "in_network_call": id,
        "entry": entry,
        "size": put.size,
        "bundle": bundle,
    }))
}
