//! One run compute handed this computer, started here as Steps or, left by an earlier load, found by its
//! name: waited on, each phase a `note`, then kept or queued again if a fetch failed across a load;
//! stopped, keeping nothing, as compute's row asks once its call ended; then what is in use is said.
use abi::role::halo::{
    self, FollowAsk, Phase, ProcessAsk, Reads, RunOutcome, Started, Stopped, Waited,
};
use compute::workload::Workload;
use compute::{
    Body, Call, End, Event, KeptFile, KeptFiles, Note, Offer, Op, Outcome, Output, Query, Refused,
    Reply, Run, Told, stream,
};
use halo_queue::Come;
use program::{Ctx, Error, unexpected_reply};

use crate::{RESTARTED, answered, cut, land, process, requeue, steps, submit, taken, takes, used};

#[derive(Clone, Copy)]
pub(crate) enum Pickup {
    Started,
    Adopted,
    Unanswered,
}

struct Said {
    id: u64,
    assigned: u64,
    seq: u64,
    pickup: Pickup,
}

impl Said {
    fn of(row: &Call, seq: u64, pickup: Pickup) -> Said {
        Said {
            id: row.id,
            assigned: row.assigned,
            seq,
            pickup,
        }
    }

    fn heard(&self, ctx: &Ctx) -> Result<bool, Error> {
        halo_queue::placed_still_mine(ctx, self.id, self.assigned)
    }

    async fn sent(&mut self, ctx: &Ctx, told: &Told) -> Result<(), Error> {
        let event = Event {
            id: self.id,
            seq: self.seq,
            data: told.event(),
        };
        submit(ctx, &Op::Events(vec![event])).await?;
        self.seq += 1;
        Ok(())
    }

    async fn ended(self, ctx: &Ctx, kept: halo::KeptFiles, keep: &str) -> Result<(), Error> {
        let id = self.id;
        let mut kept = match finish(kept, keep, self.pickup) {
            Finish::Requeue => {
                if !self.heard(ctx)? {
                    return Ok(());
                }
                let why = "compute found the run after a reload but its source fetch failed before the command ran";
                return requeue(ctx, id, why.into()).await;
            }
            Finish::Keep(kept) => kept,
        };
        let mut parts = in_parts(std::mem::take(&mut kept.files));
        kept.files = parts.pop().unwrap_or_default();
        let (assigned, events) = (self.assigned, self.seq);
        let part = |files| Op::KeptPart {
            id,
            assigned,
            files,
        };
        let last = Op::KeptFiles { id, events, kept };
        for op in parts.into_iter().map(part).chain([last]) {
            if !self.heard(ctx)? {
                return Ok(());
            }
            if let Err(error) = land(ctx, &op).await {
                if !self.heard(ctx)? {
                    return Ok(());
                }
                return self.refused(ctx, error.message).await;
            }
        }
        Ok(())
    }

    async fn refused(mut self, ctx: &Ctx, why: String) -> Result<(), Error> {
        let refused = Refused {
            run: self.id,
            error: why,
        };
        self.sent(ctx, &Told::Refused(refused)).await?;
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end: End::Complete(stream::end()),
        };
        submit(ctx, &end).await
    }
}

pub fn line(run: &str, phase: Phase) -> String {
    match phase {
        Phase::Placing => format!("{run} places its inputs"),
        Phase::Running => format!("{run} is running"),
        Phase::Keeping => format!("{run} keeps its log and out"),
    }
}

pub(crate) enum Finish {
    Keep(KeptFiles),
    Requeue,
}

pub(crate) fn finish(mut kept: halo::KeptFiles, keep: &str, pickup: Pickup) -> Finish {
    let unfetched = steps::take_fetch_mark(&mut kept);
    let (outcome, line) = match kept.outcome {
        RunOutcome::Failed if unfetched => {
            if let Pickup::Adopted = pickup {
                return Finish::Requeue;
            }
            (
                Outcome::Errored,
                format!(
                    "its source did not come from forge, so its command never ran: {}",
                    kept.line
                ),
            )
        }
        RunOutcome::Passed => (Outcome::Passed, kept.line),
        RunOutcome::Failed => (Outcome::Failed, kept.line),
        RunOutcome::Errored => (Outcome::Errored, kept.line),
        RunOutcome::Cancelled => (Outcome::Cancelled, kept.line),
    };
    let files = kept.files.into_iter().map(|file| KeptFile {
        path: steps::kept_at(keep, &file.path),
        size: file.size,
        chunks: file.chunks,
        exec: file.exec,
    });
    let outputs = kept.outputs.into_iter().map(|output| Output {
        path: steps::output_at(&output.path),
        blob: output.blob,
        size: output.size,
    });
    Finish::Keep(KeptFiles {
        outcome,
        exit_code: kept.exit_code,
        line,
        tail: kept.tail,
        files: files.collect(),
        outputs: outputs.collect(),
    })
}

const LOOKUPS_A_PART: usize = 200;

/// What a run left, in parts of so many files that a block which takes one in has time for what
/// others sent. Compute and files look up each path and each chunk, so a file counts for both.
pub(crate) fn in_parts(files: Vec<KeptFile>) -> Vec<Vec<KeptFile>> {
    let mut parts = Vec::new();
    let mut part = Vec::new();
    let mut lookups = 0;
    for file in files {
        let its_lookups = 1 + file.chunks.len();
        let is_full = !part.is_empty() && lookups + its_lookups > LOOKUPS_A_PART;
        if is_full {
            parts.push(std::mem::take(&mut part));
            lookups = 0;
        }
        lookups += its_lookups;
        part.push(file);
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

pub fn put_here(kept: &halo::KeptFiles) -> Vec<program::BlobId> {
    let chunks = (kept.files.iter()).flat_map(|file| file.chunks.iter().copied());
    let outputs = kept.outputs.iter().map(|output| output.blob);
    let put: std::collections::BTreeSet<program::BlobId> = chunks.chain(outputs).collect();
    put.into_iter().collect()
}

fn command(id: u64, assigned: u64) -> String {
    format!("{id}-{assigned}")
}

/// The run a command of that name is, and the block it was handed here at.
pub(crate) fn run_named(command: &str) -> Option<(u64, u64)> {
    let (id, assigned) = command.split_once('-')?;
    id.parse().ok().zip(assigned.parse().ok())
}

pub fn named(row: &Call) -> String {
    command(row.id, row.assigned)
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

pub(crate) async fn taken_up(
    ctx: &Ctx,
    node: &Vec<u8>,
    row: Call,
    come: Come,
    offer: Option<Offer>,
) -> Result<(), Error> {
    let ended = match come {
        Come::Due => run(ctx, row, offer).await,
        Come::Left => adopt(ctx, row, offer).await,
        Come::Refused(why) => refused(ctx, row, why).await,
    };
    ended?;
    used::left(ctx, node).await
}

async fn adopt(ctx: &Ctx, row: Call, offer: Option<Offer>) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next, Pickup::Adopted).await,
        Left::Unstarted => run(ctx, row, offer).await,
        Left::Lost(why) => requeue(ctx, row.id, why).await,
    }
}

async fn refused(ctx: &Ctx, row: Call, why: String) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next, Pickup::Unanswered).await,
        Left::Unstarted | Left::Lost(_) => cut(ctx, row, why).await,
    }
}

async fn resumed(
    ctx: &Ctx,
    row: Call,
    command: u64,
    seq: u64,
    pickup: Pickup,
) -> Result<(), Error> {
    let said = Said::of(&row, seq, pickup);
    match abi::decode::<Run>(&row.ask) {
        Ok(run) => waited(ctx, said, command, &run).await,
        Err(fault) => {
            let why = format!("the run did not decode: {}", fault.sentence);
            said.refused(ctx, why).await
        }
    }
}

async fn run(ctx: &Ctx, row: Call, offer: Option<Offer>) -> Result<(), Error> {
    let mut said = Said::of(&row, 0, Pickup::Started);
    if !said.heard(ctx)? {
        return Ok(());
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
    let reads = match may_read(ctx, &row).await {
        Ok(Some(reads)) => reads,
        Ok(None) => return Ok(()),
        Err(error) => return said.refused(ctx, error.message).await,
    };
    let read = Body::read(&run.body).and_then(|body| Workload::read(body.job));
    let env = ctx.env();
    let forge = env.role(forge_trait::NAME).ok().map(String::as_str);
    let is_held_to_less = reads != Reads::Everything;
    let asked =
        read.and_then(|read| steps::steps(named(&row), &read, run.account, &offer, forge, reads));
    let (steps, reads) = match asked {
        Ok(asked) => asked,
        Err(why) => return said.refused(ctx, why).await,
    };
    let ask = ProcessAsk::StepsThatRead { steps, reads };
    let knows_reads = takes(ctx, &ask).await?;
    if !said.heard(ctx)? {
        return Ok(());
    }
    if !knows_reads && is_held_to_less {
        let note = Note {
            line: format!("{}: {READS_ALL}", compute::named(said.id, &run)),
            ..Note::default()
        };
        said.sent(ctx, &Told::Note(note)).await?;
    }
    let ask = match ask {
        ProcessAsk::StepsThatRead { steps, .. } if !knows_reads => ProcessAsk::Steps(steps),
        ask => ask,
    };
    let started: Started = match process(ctx, &ask).await {
        Ok(started) => started,
        Err(error) => return said.refused(ctx, error.message).await,
    };
    waited(ctx, said, started.id, &run).await
}

const READS_ALL: &str = "this computer's core is from before a command was held to what it may read of the network, so what runs here can read all of it";

/// What the run's command may read as it starts, none once the run is over.
async fn may_read(ctx: &Ctx, row: &Call) -> Result<Option<Reads>, Error> {
    match answered(ctx, row.assigned, &Query::RunReads { id: row.id }).await? {
        Reply::RunReads(reads) => Ok(reads),
        other => Err(unexpected_reply(&ctx.env().program, "RunReads", &other)),
    }
}

async fn stopped(ctx: &Ctx, command: u64) -> Result<(), Error> {
    let stop = ProcessAsk::Stop { id: command };
    let _: Option<Stopped> = process(ctx, &stop).await?;
    loop {
        match process::<Waited>(ctx, &next(command)).await {
            Ok(Waited::Beat | Waited::Logged { .. } | Waited::Phase(_)) => continue,
            Ok(Waited::KeptFiles(kept)) => {
                return taken(ctx, put_here(&kept)).await;
            }
            Ok(_) | Err(_) => return Ok(()),
        }
    }
}

pub(crate) const STOPS_FOLLOWED: u32 = 3;

pub(crate) fn stops_followed(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: STOPS_FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![compute::STOPS.key(&node.to_vec())],
    }
}

pub(crate) fn stops(event: &halo::Event) -> Result<Option<Vec<(u64, u64)>>, Error> {
    let Some(written) = halo_queue::written(event, STOPS_FOLLOWED) else {
        return Ok(None);
    };
    let asked = written.into_iter().filter(|(_, stands)| *stands);
    let named = asked.map(|(key, _)| {
        let (_, id, assigned) = compute::STOPS.key_of(&key)?;
        Ok((id, assigned))
    });
    named.collect::<Result<_, _>>().map(Some)
}

pub(crate) async fn stopped_as_asked(
    ctx: &Ctx,
    node: &[u8],
    (id, assigned): (u64, u64),
) -> Result<(), Error> {
    let row = (node.to_vec(), id, assigned);
    if !compute::STOPS.row_of(ctx, &ctx.env().program, &row)? {
        return Ok(());
    }
    let name = command(id, assigned);
    if let Some(started) = process::<Option<Started>>(ctx, &ProcessAsk::Held { name }).await? {
        stopped(ctx, started.id).await?;
    }
    land(ctx, &Op::Stopped { id, assigned }).await.map(drop)
}

fn next(command: u64) -> ProcessAsk {
    ProcessAsk::NextFiles {
        id: command,
        every_ms: None,
    }
}

async fn waited(ctx: &Ctx, mut said: Said, command: u64, run: &Run) -> Result<(), Error> {
    let id = said.id;
    loop {
        match process::<Waited>(ctx, &next(command)).await {
            Ok(Waited::KeptFiles(kept)) => {
                let put = put_here(&kept);
                let ended = said.ended(ctx, kept, &run.keep).await;
                return ended.and(taken(ctx, put).await);
            }
            _ if !said.heard(ctx)? => return stopped(ctx, command).await,
            Ok(Waited::Beat | Waited::Logged { .. }) => continue,
            Ok(Waited::Phase(phase)) => {
                let note = Note {
                    line: line(&compute::named(id, run), phase),
                    ..Note::default()
                };
                said.sent(ctx, &Told::Note(note)).await?;
            }
            Ok(_) => {
                let why = "the host answered a confined run as it answers a command".to_owned();
                return said.refused(ctx, why).await;
            }
            Err(error) => return said.refused(ctx, error.message).await,
        }
    }
}
