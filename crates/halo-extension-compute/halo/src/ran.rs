//! One run compute handed this computer, started here or, left by an earlier load, found by its name:
//! its confined run waited on with an `alive` beat every `every` ms (stopped once cancelled), each
//! phase a `note`, and what it kept landed on the chain, then this node's upload custody ended.
use abi::role::halo::{self, Confined, Phase, ProcessAsk, RunOutcome, Started, Stopped, Waited};
use compute::{Call, End, Event, KeptFile, KeptFiles, Offer, Op, Outcome, Output, Run};
use program::{Ctx, Error};
use serde_json::{Value, json};

use crate::inject::{self, Injected};
use crate::{RESTARTED, inputs, land, process, requeue, submit, taken};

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

pub fn kept_of(kept: halo::KeptFiles) -> KeptFiles {
    let outcome = match kept.outcome {
        RunOutcome::Passed => Outcome::Passed,
        RunOutcome::Failed => Outcome::Failed,
        RunOutcome::Errored => Outcome::Errored,
        RunOutcome::Cancelled => Outcome::Cancelled,
    };
    let files = kept.files.into_iter().map(|file| KeptFile {
        path: file.path,
        size: file.size,
        chunks: file.chunks,
        exec: file.exec,
    });
    let outputs = kept.outputs.into_iter().map(|output| Output {
        path: output.path,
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

enum Ran {
    Ended,
    Waiting,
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

pub(crate) async fn adopt(
    ctx: &Ctx,
    row: Call,
    offer: Option<Offer>,
    node: &[u8],
) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next, node).await,
        Left::Unstarted => run(ctx, row, offer, node).await,
        Left::Lost(why) => requeue(ctx, row.id, why).await,
    }
}

pub fn starts(held: &Result<Option<Started>, Error>) -> bool {
    !matches!(held, Ok(Some(_)))
}

pub(crate) async fn admitted(
    ctx: &Ctx,
    row: Call,
    offer: Option<Offer>,
    node: &[u8],
) -> Result<(), Error> {
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match starts(&held) {
        true => run(ctx, row, offer, node).await,
        false => Ok(()),
    }
}

async fn resumed(ctx: &Ctx, row: Call, command: u64, seq: u64, node: &[u8]) -> Result<(), Error> {
    let id = row.id;
    let secrets = inject::secrets_of(&row);
    let said = Said::resumed(ctx, id, seq).await?;
    let done = match abi::decode::<Run>(&row.ask) {
        Ok(run) => waited(ctx, said, command, run.every).await,
        Err(fault) => {
            let why = format!("the run did not decode: {}", fault.sentence);
            said.refused(ctx, why).await
        }
    };
    done?;
    inject::closed(ctx, node, id, &secrets).await
}

pub(crate) async fn run(
    ctx: &Ctx,
    row: Call,
    offer: Option<Offer>,
    node: &[u8],
) -> Result<(), Error> {
    let id = row.id;
    let secrets = inject::secrets_of(&row);
    match started(ctx, row, offer, node).await? {
        Ran::Ended => inject::closed(ctx, node, id, &secrets).await,
        Ran::Waiting => Ok(()),
    }
}

async fn started(ctx: &Ctx, row: Call, offer: Option<Offer>, node: &[u8]) -> Result<Ran, Error> {
    let id = row.id;
    let said = Said { id, seq: 0 };
    let ended = |done: Result<(), Error>| done.map(|()| Ran::Ended);
    let Some(offer) = offer else {
        let why = "this node no longer offers runs".to_owned();
        return ended(said.refused(ctx, why).await);
    };
    let run: Run = match abi::decode(&row.ask) {
        Ok(run) => run,
        Err(fault) => {
            let why = format!("the run did not decode: {}", fault.sentence);
            return ended(said.refused(ctx, why).await);
        }
    };
    let mut workload = match inputs::placed(ctx, &run.body).await {
        Ok(workload) => workload,
        Err(why) => return ended(said.refused(ctx, why).await),
    };
    match inject::injected(ctx, node, id, run.account, &mut workload).await? {
        Injected::Ready => {}
        Injected::Waiting => return Ok(Ran::Waiting),
        Injected::Failed(why) => return ended(said.refused(ctx, why).await),
    }
    workload["keep"]["to"] = json!(run.keep);
    let confined = Confined {
        name: named(&row),
        requester: run.account,
        workload: workload.to_string().into_bytes(),
        read: offer.read,
        toolchains: offer.toolchains,
        connect: offer.connect,
        packs: compute::PACKS.to_owned(),
    };
    let ask = ProcessAsk::Confined(confined);
    let started: Started = match process(ctx, &ask).await {
        Ok(started) => started,
        Err(error) => return ended(said.refused(ctx, error.message).await),
    };
    ended(waited(ctx, said, started.id, run.every).await)
}

async fn waited(ctx: &Ctx, mut said: Said, command: u64, every: u64) -> Result<(), Error> {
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
                let kept = kept_of(kept);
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
