//! `bash` and `stop`: a command run by bash as far as the agent's shell reaches, kept under its
//! call's name and answered once it ends, left running in the background with its log, or streamed
//! with an `Alive` beat every `every` seconds until its end carries its `Done`; `stop` ends one.
use abi::role::halo::{Ended, Started, Stopped, Waited};
use contract::Row;
use program::{Ctx, Error};
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::answer::{Answering, Refused, Whole};
use crate::hosted::{self, Shell};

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

pub(crate) fn named(row: &Row) -> String {
    format!("{}-{}", row.id, row.assigned)
}

fn confined(id: u64) -> Refused {
    Refused::new(500, format!("command {id} answered as a confined run"))
}

pub(crate) async fn bash(
    ctx: &Ctx,
    shell: &Shell,
    name: String,
    command: &str,
    background: bool,
    beats: bool,
) -> Result<Outcome, Refused> {
    let argv = vec!["bash".to_owned(), "-c".to_owned(), command.to_owned()];
    let start = shell.kept(name, argv, background);
    let started: Started = hosted::process(ctx, &start).await?;
    let id = started.id;
    if background {
        return Ok(Outcome::Whole(in_background(&started)));
    }
    if beats {
        return Ok(Outcome::Streamed(id));
    }
    Ok(Outcome::Whole(answered(ctx, shell, id).await?))
}

pub(crate) fn in_background(started: &Started) -> Whole {
    let said = json!({ "id": started.id, "pid": started.pid, "log": started.log });
    Whole::json(&said)
}

pub(crate) async fn answered(ctx: &Ctx, shell: &Shell, id: u64) -> Result<Whole, Refused> {
    let next = shell.next(id, None);
    match hosted::process(ctx, &next).await? {
        Waited::Ended(ended) => Ok(Whole::json(&said(id, &ended))),
        Waited::Beat => Err(Refused::new(500, format!("command {id} beat unasked"))),
        Waited::Phase(_) | Waited::Kept(_) | Waited::KeptFiles(_) | Waited::Logged { .. } => {
            Err(confined(id))
        }
    }
}

pub(crate) async fn streamed(
    ctx: &Ctx,
    shell: &Shell,
    mut answering: Answering,
    command: u64,
    every: Option<u64>,
) -> Result<(), Error> {
    let every_ms = every.map(|seconds| seconds.saturating_mul(1000));
    let next = shell.next(command, every_ms);
    loop {
        match hosted::process(ctx, &next).await {
            Ok(Waited::Beat) => {
                answering
                    .sent(ctx, "alive", &json!({ "id": command }))
                    .await?
            }
            Ok(Waited::Ended(ended)) => {
                answering.sent(ctx, "ended", &said(command, &ended)).await?;
                break;
            }
            Ok(
                Waited::Phase(_) | Waited::Kept(_) | Waited::KeptFiles(_) | Waited::Logged { .. },
            ) => {
                let refused = confined(command);
                let data = json!({ "status": refused.status, "error": refused.error });
                answering.sent(ctx, "refused", &data).await?;
                break;
            }
            Err(refused) => {
                let data = json!({ "status": refused.status, "error": refused.error });
                answering.sent(ctx, "refused", &data).await?;
                break;
            }
        }
    }
    answering.ended(ctx).await
}

pub(crate) async fn stop(ctx: &Ctx, shell: &Shell, id: u64) -> Result<Whole, Refused> {
    let stopped: Option<Stopped> = hosted::process(ctx, &shell.stop(id)).await?;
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
