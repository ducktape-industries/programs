//! An ask a workspace command made through `ducktape`: an op sent or a query asked as the call's
//! agent through the call's carry, or a file the command copied in put as a blob the agent puts,
//! each answered to the command that waits on it.
use abi::role::halo::{AskedPut, LAND};
use contract::{CarriedAnswer, CarriedRequest, Op};
use program::Ctx;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::answer::Refused;
use crate::desktop;
use crate::hosted::{self, Shell};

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

fn unsaid(error: program::Error) -> String {
    Refused::of(error).error
}

pub(crate) async fn answered(
    ctx: &Ctx,
    asking: &Asking<'_>,
    ask: String,
    body: &[u8],
) -> Result<(), Refused> {
    let said = match read(body) {
        Ok(asked) => said(ctx, asking, &ask, asked).await,
        Err(why) => Err(why),
    };
    let answer = answer_of(said).to_string().into_bytes();
    let answering = asking.shell.answer(asking.command, ask, answer);
    hosted::process::<()>(ctx, &answering).await
}

async fn said(ctx: &Ctx, asking: &Asking<'_>, ask: &str, asked: Asked) -> Result<Value, String> {
    match asked {
        Asked::Call { program, op } => {
            let request = CarriedRequest::Op(op.to_string());
            acted(ctx, asking.call, ask, program, request).await
        }
        Asked::Query { program, query } => {
            let request = CarriedRequest::Query(query.to_string());
            acted(ctx, asking.call, ask, program, request).await
        }
        Asked::BlobPut { kind } => put(ctx, asking, ask, kind).await,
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
    let output = ctx.call_raw(LAND, abi::encode(&asked)).await;
    let carried: CarriedAnswer =
        abi::decode(&output.map_err(unsaid)?).map_err(|fault| fault.sentence)?;
    match carried {
        CarriedAnswer::Answered(text) => {
            serde_json::from_str(&text).map_err(|fault| fault.to_string())
        }
        CarriedAnswer::Refused(why) => Err(why),
    }
}

async fn put(ctx: &Ctx, asking: &Asking<'_>, ask: &str, kind: String) -> Result<Value, String> {
    let taking = asking
        .shell
        .put_asked(asking.command, ask.to_owned(), kind.clone());
    let put: AskedPut = (hosted::process(ctx, &taking).await).map_err(|refused| refused.error)?;
    let id = blob_id(&put.blob);
    let entry = json!({ "id": id, "kind": kind, "len": put.len });
    let op = json!({ "put": { "blobs": [entry] } });
    let acted = match desktop::blobs_program(ctx).await {
        Ok(blobs) => {
            let request = CarriedRequest::Op(op.to_string());
            acted(ctx, asking.call, ask, blobs, request).await
        }
        Err(error) => Err(unsaid(error)),
    };
    let released = desktop::let_go_of(ctx, put.bundle, &kind).await;
    let bundle = acted?;
    released.map_err(unsaid)?;
    Ok(json!({
        "blob": abi::hex(put.blob.digest()),
        "in_network_call": id,
        "entry": entry,
        "size": put.size,
        "bundle": bundle,
    }))
}
