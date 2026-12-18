//! One run compute handed this computer, started here as Steps where its halo takes them (else as
//! the older Confined) or, left by an earlier load, found by its name: waited on with an `alive` beat
//! every `every` ms (stopped once cancelled), each phase a `note`, what it kept landed, its custody ended.
use abi::role::halo::{
    self, Confined, PROCESS_TAKES, Phase, ProcessAsk, RunOutcome, Started, Stopped, Waited,
};
use compute::{Call, End, Event, KeptFile, KeptFiles, Offer, Op, Outcome, Output, Run};
use program::{Ctx, Error};
use serde_json::{Value, json};

use crate::{RESTARTED, inputs, land, process, requeue, steps, submit, taken};

struct Said {
    id: u64,
    seq: u64,
}

impl Said {
    async fn resumed(ctx: &Ctx, id: u64, seq: u64) -> Result<Said, Error> {
        let mut said = Said { id, seq };
        said.sent(ctx, "alive", &alive(id, Waited::Beat)).await?;
        Ok(said)
    }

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

pub fn kept_of(kept: halo::KeptFiles, tree: Option<&str>) -> KeptFiles {
    let passed = matches!(kept.outcome, RunOutcome::Passed);
    let outcome = match kept.outcome {
        RunOutcome::Passed => Outcome::Passed,
        RunOutcome::Failed => Outcome::Failed,
        RunOutcome::Errored => Outcome::Errored,
        RunOutcome::Cancelled => Outcome::Cancelled,
    };
    let files = kept.files.into_iter().map(|file| KeptFile {
        path: match tree {
            Some(keep) => steps::kept_at(keep, &file.path, passed),
            None => file.path,
        },
        size: file.size,
        chunks: file.chunks,
        exec: file.exec,
    });
    let outputs = kept.outputs.into_iter().map(|output| Output {
        path: match tree {
            Some(_) => steps::output_at(&output.path),
            None => output.path,
        },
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

pub fn alive(id: u64, beat: Waited) -> Value {
    match beat {
        Waited::Logged { bytes, line } => {
            json!({ "run": id, "log": { "bytes": bytes, "line": line } })
        }
        _ => json!({ "run": id }),
    }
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

async fn takes_steps(ctx: &Ctx) -> bool {
    let answer = ctx.call_raw(PROCESS_TAKES, Vec::new()).await;
    let tags = answer
        .ok()
        .and_then(|answer| abi::decode::<Vec<u8>>(&answer).ok());
    tags.is_some_and(|tags| steps::taken(&tags))
}

fn confined(name: String, run: &Run, mut workload: Value, offer: Offer) -> ProcessAsk {
    workload["keep"]["to"] = json!(run.keep);
    ProcessAsk::Confined(Confined {
        name,
        requester: run.account,
        workload: workload.to_string().into_bytes(),
        read: offer.read,
        toolchains: offer.toolchains,
        connect: offer.connect,
        packs: compute::PACKS.to_owned(),
    })
}

async fn resumed(ctx: &Ctx, row: Call, command: u64, seq: u64) -> Result<(), Error> {
    let said = Said::resumed(ctx, row.id, seq).await?;
    match abi::decode::<Run>(&row.ask) {
        Ok(run) => {
            let tree = takes_steps(ctx).await.then_some(run.keep);
            waited(ctx, said, command, run.every, tree).await
        }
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
    let chain = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let read = steps::Workload::read(&workload)
        .and_then(|read| steps::steps(named(&row), &read, run.account, &chain, &offer));
    let asked = match read {
        Ok(asked) => asked,
        Err(why) => return said.refused(ctx, why).await,
    };
    let tree = takes_steps(ctx).await;
    let ask = match tree {
        true => ProcessAsk::Steps(asked),
        false => confined(named(&row), &run, workload, offer),
    };
    if stopping(ctx, id)? {
        return said.cancelled(ctx).await;
    }
    let started: Started = match process(ctx, &ask).await {
        Ok(started) => started,
        Err(error) => return said.refused(ctx, error.message).await,
    };
    let tree = tree.then_some(run.keep);
    waited(ctx, said, started.id, run.every, tree).await
}

async fn waited(
    ctx: &Ctx,
    mut said: Said,
    command: u64,
    every: u64,
    tree: Option<String>,
) -> Result<(), Error> {
    let id = said.id;
    let next = ProcessAsk::NextFiles {
        id: command,
        every_ms: Some(every),
    };
    let mut stopped = false;
    loop {
        match process::<Waited>(ctx, &next).await {
            Ok(beat @ (Waited::Beat | Waited::Logged { .. })) => {
                if !stopped && stopping(ctx, id)? {
                    let _: Result<Option<Stopped>, _> =
                        process(ctx, &ProcessAsk::Stop { id: command }).await;
                    stopped = true;
                }
                said.sent(ctx, "alive", &alive(id, beat)).await?;
            }
            Ok(Waited::Phase(phase)) => {
                let note = json!({ "line": line(id, phase) });
                said.sent(ctx, "note", &note).await?;
            }
            Ok(Waited::KeptFiles(kept)) => {
                let kept = kept_of(kept, tree.as_deref());
                let put = put_here(&kept);
                let events = said.seq;
                land(ctx, &Op::KeptFiles { id, events, kept }).await?;
                return taken(ctx, put).await;
            }
            Ok(Waited::Kept(_)) => {
                let why = "the host answered Kept, which carries no modes, to NextFiles".to_owned();
                return said.refused(ctx, why).await;
            }
            Ok(Waited::Asked { .. }) => {
                let why = "the host answered an ask for a confined run".to_owned();
                return said.refused(ctx, why).await;
            }
            Ok(Waited::Ended(_)) => {
                let why = "the host answered a command's end for a confined run".to_owned();
                return said.refused(ctx, why).await;
            }
            Err(error) => return said.refused(ctx, error.message).await,
        }
    }
}
