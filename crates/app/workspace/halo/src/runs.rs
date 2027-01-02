//! `bash` and `stop`: a command run by bash as far as its call reaches, kept under the call's name and
//! answered once it ends, a background one's stream saying first where its log is; `stop` ends one by
//! its call, as does the chain's row to stop it, which this node takes away once it is stopped.
use abi::role::halo::{Ended, Event, FollowAsk, ProcessAsk, Started, Stopped, Waited};
use contract::{Begun, Note, Op, Ran};
use halo_queue::Call;
use program::{Ctx, Error, wrong_state};

use crate::answer::{Refused, Whole};
use crate::ask::{self, Asking};
use crate::hosted::{self, Shell};
use crate::in_answer::InAnswer;
use crate::long;
use crate::named::LettingGo;

fn text(bytes: Vec<u8>) -> (Option<String>, Option<String>) {
    match String::from_utf8(bytes) {
        Ok(text) => (Some(text), None),
        Err(fault) => (None, Some(abi::hex(fault.as_bytes()))),
    }
}

pub(crate) struct Command {
    pub(crate) call: u64,
    pub(crate) requester: String,
    pub(crate) node: Vec<u8>,
    pub(crate) started: Started,
}

pub(crate) fn begun(command: &Command) -> Note {
    let node = abi::hex(&command.node);
    Note {
        line: format!("command {} runs on node {node}", command.call),
        started: Some(Begun {
            id: command.call,
            node,
            pid: command.started.pid,
            log: command.started.log.clone(),
        }),
    }
}

pub(crate) fn said(command: &Command, ended: Ended) -> Ran {
    let (stdout, stdout_hex) = text(ended.stdout);
    let (stderr, stderr_hex) = text(ended.stderr);
    Ran {
        id: command.call,
        node: abi::hex(&command.node),
        log: command.started.log.clone(),
        exit_code: ended.exit_code,
        signal: ended.signal,
        stdout,
        stdout_hex,
        stderr,
        stderr_hex,
        stdout_long: None,
        stderr_long: None,
    }
}

async fn ran(ctx: &Ctx, shell: &Shell, command: &Command, mut ended: Ended) -> Ran {
    let call = command.call;
    let (out, err) = (format!("{call}-stdout.txt"), format!("{call}-stderr.txt"));
    let stdout_long = long::output(ctx, shell, &out, &mut ended.stdout).await;
    let stderr_long = long::output(ctx, shell, &err, &mut ended.stderr).await;
    Ran {
        stdout_long,
        stderr_long,
        ..said(command, ended)
    }
}

pub(crate) const STOPPING_FOLLOWED: u32 = 4;

fn name_of(call: u64, assigned: u64) -> String {
    format!("{call}-{assigned}")
}

pub(crate) fn named(row: &Call) -> String {
    name_of(row.id, row.assigned)
}

pub(crate) enum Start {
    Kept,
    Asking,
}

pub(crate) struct Kept {
    pub(crate) name: String,
    pub(crate) call: u64,
    pub(crate) requester: String,
    pub(crate) node: Vec<u8>,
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
        requester: row.requester.clone(),
        node: row.node.clone(),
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
) -> Result<Command, Refused> {
    let argv = vec!["bash".to_owned(), "-c".to_owned(), command.to_owned()];
    let start = match (kept.start, background) {
        (Start::Asking, false) => shell.asking(kept.name, argv),
        (Start::Asking, true) | (Start::Kept, _) => shell.kept(kept.name, argv, background),
    };
    let started: Started = hosted::process(ctx, &start).await?;
    let withdrawn = (halo_queue::placed_call(ctx, kept.call).map_err(Refused::of)?).is_none();
    if withdrawn {
        let _: Option<Stopped> = hosted::process(ctx, &shell.stop(started.id)).await?;
    }
    Ok(Command {
        call: kept.call,
        requester: kept.requester,
        node: kept.node,
        started,
    })
}

pub(crate) async fn answered(
    ctx: &Ctx,
    shell: &Shell,
    command: &Command,
    letting_go: &mut LettingGo<'_>,
) -> Result<Whole, Refused> {
    let id = command.started.id;
    let reads = workspace::READS.row_of(ctx, &ctx.env().program, &command.call);
    let reads = reads.map_err(Refused::of)?;
    let asking = Asking {
        shell,
        call: command.call,
        requester: &command.requester,
        reads: reads.as_deref(),
        command: id,
    };
    let beside = hosted::hands_asks_beside(ctx).await;
    let mut in_answer = InAnswer::none_yet(letting_go);
    let ended = loop {
        let next = match beside {
            true => shell.next_beside(id, in_answer.held()),
            false => shell.next(id),
        };
        match in_answer.beside(hosted::process(ctx, &next)).await? {
            Waited::Ended(ended) => break ended,
            Waited::Asked { ask, body } => {
                let answer = ask::answered(ctx, &asking, ask.clone(), body);
                in_answer.takes(ask, answer);
            }
            Waited::Beat => return Err(Refused::new(500, format!("command {id} beat unasked"))),
            Waited::Phase(_) | Waited::KeptFiles(_) | Waited::Logged { .. } => {
                return Err(confined(id));
            }
        }
        if !beside {
            in_answer.over().await?;
        }
    };
    let _heard_by_nobody = in_answer.over().await;
    Ok(Whole::json(&ran(ctx, shell, command, ended).await))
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
    let stopped = stop_kept(ctx, node, (call, assigned), agent).await;
    stopped.map_err(|refused| wrong_state(refused.error))?;
    let told = Op::Stopped { call, assigned };
    hosted::land(ctx, &told).await.map(drop)
}

async fn stop_kept(
    ctx: &Ctx,
    node: &[u8],
    (call, assigned): (u64, u64),
    agent: u64,
) -> Result<Option<Stopped>, Refused> {
    let name = name_of(call, assigned);
    let held: Option<Started> = hosted::process(ctx, &ProcessAsk::Held { name }).await?;
    let Some(started) = held else {
        return Ok(None);
    };
    let reach = workspace::placed_reach(ctx, call, node, agent).map_err(Refused::of)?;
    let shell = Shell::of(agent, Some(reach));
    hosted::process(ctx, &shell.stop(started.id)).await
}

pub(crate) async fn stop(ctx: &Ctx, node: &[u8], call: u64, agent: u64) -> Result<Whole, Refused> {
    let ended = || Refused::new(404, format!("command {call} ended before it was stopped"));
    let row = halo_queue::placed_call(ctx, call).map_err(Refused::of)?;
    let row = row.filter(|row| row.node == node).ok_or_else(ended)?;
    let stopped = stop_kept(ctx, node, (call, row.assigned), agent).await?;
    let stopped = stopped.ok_or_else(ended)?;
    Ok(Whole::json(&contract::Stopped {
        id: call,
        stopped: stopped.stopped,
        exit_code: stopped.exit_code,
        signal: stopped.signal,
    }))
}
