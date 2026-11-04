//! `bash` and `stop`: a command run by bash in the service's folder, answered once it ends, kept
//! running in the background with its log, or streamed with an `alive` beat every `every` seconds
//! until it ends; `stop` kills one with its process group.
use abi::role::egress::{Ended, ProcessAsk, Started, Stopped, Waited};
use program::Ctx;
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::answer::{self, Refused, Whole};
use crate::check::Checked;
use crate::hosted;

fn text(bytes: &[u8], name: &str, said: &mut Map<String, Value>) {
    match std::str::from_utf8(bytes) {
        Ok(text) => said.insert(name.to_owned(), json!(text)),
        Err(_) => {
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            said.insert(format!("{name}_hex"), json!(hex))
        }
    };
}

pub(crate) fn said(id: u64, ended: &Ended) -> Value {
    let mut said = Map::new();
    said.insert("id".into(), json!(id));
    said.insert("exit_code".into(), json!(ended.exit_code));
    if let Some(signal) = ended.signal {
        said.insert("signal".into(), json!(signal));
    }
    text(&ended.stdout, "stdout", &mut said);
    text(&ended.stderr, "stderr", &mut said);
    Value::Object(said)
}

pub(crate) async fn bash(
    ctx: &Ctx,
    checked: &Checked,
    command: &str,
    background: bool,
) -> Result<Outcome, Refused> {
    let argv = vec!["bash".to_owned(), "-c".to_owned(), command.to_owned()];
    let start = ProcessAsk::Start { argv, background };
    let started: Started = hosted::process(ctx, &start).await?;
    let id = started.id;
    if background {
        let said = json!({ "id": id, "pid": started.pid, "log": started.log });
        return Ok(Outcome::Whole(Whole::json(&said)));
    }
    if checked.every.is_some() {
        return Ok(Outcome::Streamed(id));
    }
    let next = ProcessAsk::Next { id, every_ms: None };
    match hosted::process(ctx, &next).await? {
        Waited::Ended(ended) => Ok(Outcome::Whole(Whole::json(&said(id, &ended)))),
        Waited::Beat => Err(Refused::new(500, format!("command {id} beat unasked"))),
    }
}

pub(crate) async fn streamed(ctx: &Ctx, id: u64, every: Option<u64>) {
    let every_ms = every.map(|seconds| seconds.saturating_mul(1000));
    let next = ProcessAsk::Next { id, every_ms };
    loop {
        match hosted::process(ctx, &next).await {
            Ok(Waited::Beat) => answer::sent(ctx, "alive", &json!({ "id": id })),
            Ok(Waited::Ended(ended)) => {
                answer::sent(ctx, "ended", &said(id, &ended));
                break;
            }
            Err(refused) => {
                let data = json!({ "status": refused.status, "error": refused.error });
                answer::sent(ctx, "refused", &data);
                break;
            }
        }
    }
    answer::streamed_end(ctx);
}

pub(crate) async fn stop(ctx: &Ctx, id: u64) -> Result<Whole, Refused> {
    let stopped: Option<Stopped> = hosted::process(ctx, &ProcessAsk::Stop { id }).await?;
    let Some(stopped) = stopped else {
        return Err(Refused::new(
            404,
            format!("no command {id} on this computer"),
        ));
    };
    let said = json!({
        "id": id,
        "stopped": stopped.stopped,
        "exit_code": stopped.exit_code,
        "signal": stopped.signal,
    });
    Ok(Whole::json(&said))
}
