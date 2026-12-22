//! `bash` and `stop`: a command run by bash as far as the agent's shell reaches, kept under its
//! call's name and answered once it ends or left running in the background with its log; `stop` ends
//! one, as does the chain's row to stop it, which this node takes away once it is stopped.
use abi::role::halo::{Ended, Event, FollowAsk, ProcessAsk, Started, Stopped, Waited};
use contract::Op;
use halo_queue::Call;
use program::{Ctx, Error, wrong_state};
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::answer::{Refused, Whole};
use crate::ask::{self, Asking};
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

pub(crate) const STOPPING_FOLLOWED: u32 = 4;

fn command(call: u64, assigned: u64) -> String {
    format!("{call}-{assigned}")
}

pub(crate) fn named(row: &Call) -> String {
    command(row.id, row.assigned)
}

pub(crate) enum Start {
    Kept,
    Asking,
}

pub(crate) struct Kept {
    pub(crate) name: String,
    pub(crate) call: u64,
    pub(crate) start: Start,
}

pub(crate) fn kept(ctx: &Ctx, row: &Call) -> Result<Kept, Refused> {
    let carried = workspace::CARRIES.row_of(ctx, &ctx.env().program, &row.id);
    let start = match carried.map_err(Refused::of)? {
        Some(_) => Start::Asking,
        None => Start::Kept,
    };
    Ok(Kept {
        name: named(row),
        call: row.id,
        start,
    })
}

fn confined(id: u64) -> Refused {
    Refused::new(500, format!("command {id} answered as a confined run"))
}

pub(crate) async fn bash(
    ctx: &Ctx,
    shell: &Shell,
    kept: Kept,
    command: &str,
    background: bool,
) -> Result<Outcome, Refused> {
    let argv = vec!["bash".to_owned(), "-c".to_owned(), command.to_owned()];
    let start = match (kept.start, background) {
        (Start::Asking, false) => shell.asking(kept.name, argv),
        (Start::Asking, true) | (Start::Kept, _) => shell.kept(kept.name, argv, background),
    };
    let started: Started = hosted::process(ctx, &start).await?;
    let id = started.id;
    let withdrawn = (halo_queue::placed_call(ctx, kept.call).map_err(Refused::of)?).is_none();
    if withdrawn {
        stop(ctx, shell, id).await?;
    }
    if background {
        return Ok(Outcome::Whole(in_background(&started)));
    }
    Ok(Outcome::Whole(answered(ctx, shell, kept.call, id).await?))
}

pub(crate) fn in_background(started: &Started) -> Whole {
    let said = json!({ "id": started.id, "pid": started.pid, "log": started.log });
    Whole::json(&said)
}

pub(crate) async fn answered(
    ctx: &Ctx,
    shell: &Shell,
    call: u64,
    id: u64,
) -> Result<Whole, Refused> {
    let next = shell.next(id);
    let asking = Asking {
        shell,
        call,
        command: id,
    };
    loop {
        match hosted::process(ctx, &next).await? {
            Waited::Ended(ended) => return Ok(Whole::json(&said(id, &ended))),
            Waited::Asked { ask, body } => ask::answered(ctx, &asking, ask, &body).await?,
            Waited::Beat => return Err(Refused::new(500, format!("command {id} beat unasked"))),
            Waited::Phase(_) | Waited::Kept(_) | Waited::KeptFiles(_) | Waited::Logged { .. } => {
                return Err(confined(id));
            }
        }
    }
}

pub(crate) fn followed(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: STOPPING_FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![workspace::STOPPING.key(&node.to_vec())],
    }
}

pub(crate) fn stopping(event: &Event) -> Result<Option<Vec<(u64, u64)>>, Error> {
    let Some(written) = halo_queue::written(event, STOPPING_FOLLOWED) else {
        return Ok(None);
    };
    let put = written.into_iter().filter(|(_, stands)| *stands);
    let named = put.map(|(key, _)| {
        let (_, call, assigned) = workspace::STOPPING.key_of(&key)?;
        Ok((call, assigned))
    });
    named.collect::<Result<_, _>>().map(Some)
}

pub(crate) async fn stopped(
    ctx: &Ctx,
    node: &[u8],
    (call, assigned): (u64, u64),
) -> Result<(), Error> {
    let program = &ctx.env().program;
    let row = (node.to_vec(), call, assigned);
    let Some(agent) = workspace::STOPPING.row_of(ctx, program, &row)? else {
        return Ok(());
    };
    let refused = |refused: Refused| wrong_state(refused.error);
    let name = command(call, assigned);
    let held = hosted::process(ctx, &ProcessAsk::Held { name }).await;
    let held: Option<Started> = held.map_err(refused)?;
    if let Some(started) = held {
        let reach = workspace::REACHES.row_of(ctx, program, &(node.to_vec(), agent))?;
        let shell = Shell::of(agent, reach, hosted::halo(ctx).await).map_err(refused)?;
        stop(ctx, &shell, started.id).await.map_err(refused)?;
    }
    let told = Op::Stopped { call, assigned };
    hosted::land(ctx, &told).await.map(drop)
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
