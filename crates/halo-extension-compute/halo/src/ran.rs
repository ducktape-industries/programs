//! One run compute handed this computer, started here as Steps or, left by an earlier load, found by its
//! name: waited on, each phase a `note`, what it kept landed under its keep folder, its custody ended;
//! stopped, keeping nothing, as compute's row asks once its call ended; then the disk left free is said.
use abi::open::Open;
use abi::role::halo::{
    self, FollowAsk, HALO_COUNTED, HaloCounted, Phase, ProcessAsk, RunOutcome, Started, Stopped,
    Waited,
};
use compute::{
    Call, End, Event, Job, KeptFile, KeptFiles, Note, Offer, Op, Outcome, Output, Refused, Run,
    Told, stream,
};
use halo_queue::Come;
use program::{Ctx, Error, code};

use crate::{RESTARTED, cut, land, process, requeue, steps, submit, taken};

struct Said {
    id: u64,
    assigned: u64,
    seq: u64,
}

impl Said {
    fn of(row: &Call, seq: u64) -> Said {
        Said {
            id: row.id,
            assigned: row.assigned,
            seq,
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

pub fn kept_of(kept: halo::KeptFiles, keep: &str) -> KeptFiles {
    let (unfetched, files): (Vec<_>, Vec<_>) =
        (kept.files.into_iter()).partition(|file| steps::says_unfetched(&file.path));
    let (outcome, line) = match kept.outcome {
        RunOutcome::Failed if !unfetched.is_empty() => (
            Outcome::Errored,
            format!(
                "its source did not come from forge, so its command never ran: {}",
                kept.line
            ),
        ),
        RunOutcome::Passed => (Outcome::Passed, kept.line),
        RunOutcome::Failed => (Outcome::Failed, kept.line),
        RunOutcome::Errored => (Outcome::Errored, kept.line),
        RunOutcome::Cancelled => (Outcome::Cancelled, kept.line),
    };
    let files = files.into_iter().map(|file| KeptFile {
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
    KeptFiles {
        outcome,
        exit_code: kept.exit_code,
        line,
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

fn command(id: u64, assigned: u64) -> String {
    format!("{id}-{assigned}")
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
    says_what_is_free(ctx).await
}

async fn says_what_is_free(ctx: &Ctx) -> Result<(), Error> {
    let counted = match ctx.call_raw(HALO_COUNTED, Vec::new()).await {
        Err(older) if older.code == code::UNSUPPORTED => return Ok(()),
        counted => counted?,
    };
    let counted: Open<HaloCounted> = abi::decode(&counted).map_err(program::kernel::error_from)?;
    match counted.read().and_then(|counted| counted.disk_free) {
        Some(free) => submit(ctx, &Op::DiskFree { free }).await,
        None => Ok(()),
    }
}

async fn adopt(ctx: &Ctx, row: Call, offer: Option<Offer>) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next).await,
        Left::Unstarted => run(ctx, row, offer).await,
        Left::Lost(why) => requeue(ctx, row.id, why).await,
    }
}

async fn refused(ctx: &Ctx, row: Call, why: String) -> Result<(), Error> {
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let held = process(ctx, &ProcessAsk::Held { name: named(&row) }).await;
    match left(held, at.moved > row.assigned) {
        Left::Held(command) => resumed(ctx, row, command, at.next).await,
        Left::Unstarted | Left::Lost(_) => cut(ctx, row, why).await,
    }
}

async fn resumed(ctx: &Ctx, row: Call, command: u64, seq: u64) -> Result<(), Error> {
    let said = Said::of(&row, seq);
    match abi::decode::<Run>(&row.ask) {
        Ok(run) => waited(ctx, said, command, &run).await,
        Err(fault) => {
            let why = format!("the run did not decode: {}", fault.sentence);
            said.refused(ctx, why).await
        }
    }
}

async fn run(ctx: &Ctx, row: Call, offer: Option<Offer>) -> Result<(), Error> {
    let said = Said::of(&row, 0);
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
    let read = match Job::read(&run.body) {
        Ok(body) => steps::Workload::read(body),
        Err(why) => Err(why),
    };
    let asked = read.and_then(|read| steps::steps(named(&row), &read, run.account, &offer));
    let asked = match asked {
        Ok(asked) => asked,
        Err(why) => return said.refused(ctx, why).await,
    };
    let ask = ProcessAsk::Steps(asked);
    if !said.heard(ctx)? {
        return Ok(());
    }
    let started: Started = match process(ctx, &ask).await {
        Ok(started) => started,
        Err(error) => return said.refused(ctx, error.message).await,
    };
    waited(ctx, said, started.id, &run).await
}

async fn stopped(ctx: &Ctx, command: u64) -> Result<(), Error> {
    let stop = ProcessAsk::Stop { id: command };
    let _: Option<Stopped> = process(ctx, &stop).await?;
    loop {
        match process::<Waited>(ctx, &next(command)).await {
            Ok(Waited::Beat | Waited::Logged { .. } | Waited::Phase(_)) => continue,
            Ok(Waited::KeptFiles(kept)) => {
                return taken(ctx, put_here(&kept_of(kept, ""))).await;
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
        let answer = process::<Waited>(ctx, &next(command)).await;
        let heard = said.heard(ctx)?;
        match answer {
            Ok(Waited::KeptFiles(kept)) => {
                let kept = kept_of(kept, &run.keep);
                let put = put_here(&kept);
                if !heard {
                    return taken(ctx, put).await;
                }
                let events = said.seq;
                let landed = land(ctx, &Op::KeptFiles { id, events, kept }).await;
                if let Err(error) = landed {
                    said.refused(ctx, error.message).await?;
                }
                return taken(ctx, put).await;
            }
            _ if !heard => return stopped(ctx, command).await,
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
