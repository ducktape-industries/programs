//! One run compute handed this computer, started here as Steps or, left by an earlier load, found by
//! its name: waited on until it ends, stopped as soon as it is cancelled, each phase a `note`, what
//! it kept landed under its keep folder, its custody ended.
use abi::role::halo::{self, FollowAsk, Phase, ProcessAsk, RunOutcome, Started, Stopped, Waited};
use compute::{Call, End, Event, KeptFile, KeptFiles, Offer, Op, Outcome, Output, Run};
use program::{Ctx, Error};
use serde_json::{Value, json};

use crate::{RESTARTED, cut, inputs, land, process, requeue, steps, submit, taken};

struct Said {
    id: u64,
    seq: u64,
}

impl Said {
    async fn sent(&mut self, ctx: &Ctx, name: &str, data: &Value) -> Result<(), Error> {
        let event = Event {
            id: self.id,
            seq: self.seq,
            data: compute::event(name, &data.to_string()),
        };
        submit(ctx, &Op::Events(vec![event])).await?;
        self.seq += 1;
        Ok(())
    }

    async fn cancelled(self, ctx: &Ctx) -> Result<(), Error> {
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end: End::Cut(format!("run {} was cancelled before launch", self.id)),
        };
        submit(ctx, &end).await
    }

    async fn refused(mut self, ctx: &Ctx, why: String) -> Result<(), Error> {
        let said = json!({ "run": self.id, "error": why });
        self.sent(ctx, "refused", &said).await?;
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end: End::Complete(compute::stream_end()),
        };
        submit(ctx, &end).await
    }
}

pub fn line(id: u64, phase: Phase) -> String {
    match phase {
        Phase::Placing => format!("run {id} places its inputs"),
        Phase::Running => format!("run {id} is running"),
        Phase::Keeping => format!("run {id} keeps its log and out"),
    }
}

pub fn kept_of(kept: halo::KeptFiles, keep: &str) -> KeptFiles {
    let passed = matches!(kept.outcome, RunOutcome::Passed);
    let outcome = match kept.outcome {
        RunOutcome::Passed => Outcome::Passed,
        RunOutcome::Failed => Outcome::Failed,
        RunOutcome::Errored => Outcome::Errored,
        RunOutcome::Cancelled => Outcome::Cancelled,
    };
    let files = kept.files.into_iter().map(|file| KeptFile {
        path: steps::kept_at(keep, &file.path, passed),
        size: file.size,
        chunks: file.chunks,
        exec: file.exec,
    });
    let outputs = kept.outputs.into_iter().map(|output| Output {
        path: steps::output_at(&output.path),
        blob: output.blob,
        size: output.size,
    });
    KeptFiles {
        outcome,
        exit_code: kept.exit_code,
        line: kept.line,
        tail: kept.tail,
        files: files.collect(),
        outputs: outputs.collect(),
    }
}

pub fn put_here(kept: &KeptFiles) -> Vec<program::BlobId> {
    let chunks = (kept.files.iter()).flat_map(|file| file.chunks.iter().copied());
    let outputs = kept.outputs.iter().map(|output| output.blob);
    let put: std::collections::BTreeSet<program::BlobId> = chunks.chain(outputs).collect();
    put.into_iter().collect()
}

fn stopping(ctx: &Ctx, id: u64) -> Result<bool, Error> {
    compute::STOPPING.row_of(ctx, &ctx.env().program, &id)
}

pub fn named(row: &Call) -> String {
    format!("{}-{}", row.id, row.assigned)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Left {
    Held(u64),
    Unstarted,
    Lost(String),
}

pub fn left(held: Result<Option<Started>, Error>, ran_here: bool) -> Left {
    match held {
        Ok(Some(started)) => Left::Held(started.id),
        Ok(None) if ran_here => Left::Lost(RESTARTED.to_owned()),
        Ok(None) => Left::Unstarted,
        Err(error) => Left::Lost(error.message),
    }
}

pub(crate) async fn adopt(ctx: &Ctx, row: Call, offer: Option<Offer>) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next).await,
        Left::Unstarted => run(ctx, row, offer).await,
        Left::Lost(why) => requeue(ctx, row.id, why).await,
    }
}

pub(crate) async fn refused(ctx: &Ctx, row: Call, why: String) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next).await,
        Left::Unstarted | Left::Lost(_) => cut(ctx, row, why).await,
    }
}

async fn resumed(ctx: &Ctx, row: Call, command: u64, seq: u64) -> Result<(), Error> {
    let said = Said { id: row.id, seq };
    match abi::decode::<Run>(&row.ask) {
        Ok(run) => waited(ctx, said, command, run.keep).await,
        Err(fault) => {
            let why = format!("the run did not decode: {}", fault.sentence);
            said.refused(ctx, why).await
        }
    }
}

pub(crate) async fn run(ctx: &Ctx, row: Call, offer: Option<Offer>) -> Result<(), Error> {
    let id = row.id;
    let said = Said { id, seq: 0 };
    if stopping(ctx, id)? {
        return said.cancelled(ctx).await;
    }
    let Some(offer) = offer else {
        let why = "this node no longer offers runs".to_owned();
        return said.refused(ctx, why).await;
    };
    let run: Run = match abi::decode(&row.ask) {
        Ok(run) => run,
        Err(fault) => {
            let why = format!("the run did not decode: {}", fault.sentence);
            return said.refused(ctx, why).await;
        }
    };
    let workload = match inputs::placed(ctx, &run.body).await {
        Ok(workload) => workload,
        Err(why) => return said.refused(ctx, why).await,
    };
    if workload.get("inject").is_some() {
        let why = "a run takes no secret: its body's inject is retired".to_owned();
        return said.refused(ctx, why).await;
    }
    let read = steps::Workload::read(&workload)
        .and_then(|read| steps::steps(named(&row), &read, run.account, &offer));
    let asked = match read {
        Ok(asked) => asked,
        Err(why) => return said.refused(ctx, why).await,
    };
    let ask = ProcessAsk::Steps(asked);
    if stopping(ctx, id)? {
        return said.cancelled(ctx).await;
    }
    let started: Started = match process(ctx, &ask).await {
        Ok(started) => started,
        Err(error) => return said.refused(ctx, error.message).await,
    };
    waited(ctx, said, started.id, run.keep).await
}

async fn stop(ctx: &Ctx, command: u64) {
    let _: Result<Option<Stopped>, _> = process(ctx, &ProcessAsk::Stop { id: command }).await;
}

pub(crate) const STOPPING_FOLLOWED: u32 = 3;

pub(crate) fn stopping_followed(program: &str) -> FollowAsk {
    FollowAsk {
        id: STOPPING_FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![compute::STOPPING.key(&())],
    }
}

pub(crate) fn cancelled(event: &halo::Event) -> Result<Option<Vec<u64>>, Error> {
    let Some(written) = halo_queue::written(event, STOPPING_FOLLOWED) else {
        return Ok(None);
    };
    let added = written.into_iter().filter(|(_, stands)| *stands);
    let ids = added.map(|(key, _)| compute::STOPPING.key_of(&key));
    ids.collect::<Result<_, _>>().map(Some)
}

pub(crate) async fn stop_cancelled(ctx: &Ctx, node: &[u8], id: u64) -> Result<(), Error> {
    let row = halo_queue::placed_call(ctx, id)?.filter(|row| row.node == node);
    let Some(row) = row else {
        return Ok(());
    };
    let name = named(&row);
    if let Some(started) = process::<Option<Started>>(ctx, &ProcessAsk::Held { name }).await? {
        stop(ctx, started.id).await;
    }
    Ok(())
}

async fn waited(ctx: &Ctx, mut said: Said, command: u64, keep: String) -> Result<(), Error> {
    let id = said.id;
    let next = ProcessAsk::NextFiles {
        id: command,
        every_ms: None,
    };
    if stopping(ctx, id)? {
        stop(ctx, command).await;
    }
    loop {
        match process::<Waited>(ctx, &next).await {
            Ok(Waited::Beat | Waited::Logged { .. }) => continue,
            Ok(Waited::Phase(phase)) => {
                let note = json!({ "line": line(id, phase) });
                said.sent(ctx, "note", &note).await?;
            }
            Ok(Waited::KeptFiles(kept)) => {
                let kept = kept_of(kept, &keep);
                let put = put_here(&kept);
                let events = said.seq;
                let landed = land(ctx, &Op::KeptFiles { id, events, kept }).await;
                if let Err(error) = landed {
                    said.refused(ctx, error.message).await?;
                }
                return taken(ctx, put).await;
            }
            Ok(_) => {
                let why = "the host answered a confined run as it answers a command".to_owned();
                return said.refused(ctx, why).await;
            }
            Err(error) => return said.refused(ctx, error.message).await,
        }
    }
}
