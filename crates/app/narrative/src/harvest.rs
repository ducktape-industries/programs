//! Harvest: as harness tells a conversation's frames settled (it compacted or closed), they are
//! read a page at a time from where the last read ended, and each page a person posted in queues
//! one harvest of the agent's graph. A graph runs one job at a time over its own model (`work`).
use scheduler_contract::Schedule as _;
use std::cell::{Cell, RefCell};

use ::program::{Ctx, Error, QueryCtx, unexpected_reply};
use harness::{Body, Frame, Principal, Said, Settled, ThreadRow};
use memory::consolidate;
use memory::harvest::{self, HarvestInput};
use memory::llm::{Callback, Request};
use memory::model::Graph;

const BUSY_FOR: u64 = 720;
use store::{Item, Map, PageRequest, PageResponse};

use crate::{Asked, Busy, Job, Op, Outcome, Receipt, Work};

pub(crate) const ACTIVATED: Item<u64> = Item::new("activated");
pub(crate) const MARK: Map<u64, u64> = Map::new("mark/");
pub(crate) const QUEUE: Map<(u64, u64), Job> = Map::new("queue/");
pub(crate) const NEXT: Map<u64, u64> = Map::new("next/");
pub(crate) const BUSY: Map<u64, Busy> = Map::new("busy/");
pub(crate) const RECEIPTS: Map<(u64, u64), Receipt> = Map::new("receipt/");

const ASKED: &str = "asked";
const MOVED: &str = "the graph moved while the model answered";
const TAKEN: &str = "another job of this graph took its turn while the model answered";

#[derive(Debug)]
pub(crate) enum Replayed {
    Again,
    Failed(String),
}

pub(crate) fn receipts(
    ctx: &QueryCtx,
    agent: u64,
    page: &PageRequest,
) -> Result<PageResponse<Receipt>, Error> {
    Ok(RECEIPTS
        .range_of(ctx, &agent, page)?
        .map(|(_, receipt)| receipt))
}

pub(crate) fn queued(
    ctx: &QueryCtx,
    agent: u64,
    page: &PageRequest,
) -> Result<PageResponse<Job>, Error> {
    Ok(QUEUE.range_of(ctx, &agent, page)?.map(|(_, job)| job))
}

fn thread_row(ctx: &QueryCtx, thread: u64) -> Result<Option<ThreadRow>, Error> {
    let asked = harness::Query::Thread { thread };
    match ctx.query::<harness::Query, harness::Reply>(harness::PROGRAM, &asked)? {
        harness::Reply::Thread(row) => Ok(row),
        other => Err(unexpected_reply(harness::PROGRAM, "Thread", &other)),
    }
}

fn frames_from(
    ctx: &QueryCtx,
    thread: u64,
    from: u64,
    limit: Option<u64>,
) -> Result<PageResponse<Frame>, Error> {
    let asked = harness::Query::FramesFrom {
        thread,
        from,
        page: PageRequest { after: None, limit },
    };
    match ctx.query::<harness::Query, harness::Reply>(harness::PROGRAM, &asked)? {
        harness::Reply::Frames(frames) => Ok(frames),
        other => Err(unexpected_reply(harness::PROGRAM, "Frames", &other)),
    }
}

fn inherited(ctx: &QueryCtx, thread: u64) -> Result<u64, Error> {
    let asked = harness::Query::Inherited { thread };
    match ctx.query::<harness::Query, harness::Reply>(harness::PROGRAM, &asked)? {
        harness::Reply::Inherited(through) => Ok(through),
        other => Err(unexpected_reply(harness::PROGRAM, "Inherited", &other)),
    }
}

fn first_unread(ctx: &QueryCtx, row: &ThreadRow, upto: u64) -> Result<u64, Error> {
    let start = inherited(ctx, row.id)? + 1;
    let activated = ACTIVATED.get(ctx)?.unwrap_or(0);
    if row.opened >= activated {
        return Ok(start);
    }
    let (mut low, mut high) = (start, upto);
    while low < high {
        let middle = low + (high - low) / 2;
        let probe = frames_from(ctx, row.id, middle, Some(1))?;
        match probe.items.first() {
            Some(frame) if frame.seq < high && frame.height < activated => low = frame.seq + 1,
            _ => high = middle,
        }
    }
    Ok(low)
}

fn is_person(ctx: &QueryCtx, author: &Principal, agent: u64) -> Result<bool, Error> {
    let Principal::Account(number) = author else {
        return Ok(false);
    };
    let is_the_agent = *number == agent;
    if is_the_agent {
        return Ok(false);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::Get { number: *number };
    match ctx.query::<identity::Query, identity::Reply>(&identity, &asked)? {
        identity::Reply::Account(account) => {
            Ok(account.is_some_and(|account| matches!(account.kind(), identity::Kind::User)))
        }
        other => Err(unexpected_reply(&identity, "Account", &other)),
    }
}

pub(crate) fn settled_before(row: &ThreadRow) -> u64 {
    match row.closed {
        true => row.frames + 1,
        false => row.base,
    }
}

pub(crate) fn public_words(said: &[Said]) -> String {
    let mut words = Vec::new();
    for part in said {
        match part {
            Said::Text(text) | Said::Cited { text, .. } => words.push(text.clone()),
            Said::ToolUse { name, input, .. } if matches!(name.as_str(), "post" | "chat_post") => {
                let posted = serde_json::from_str::<serde_json::Value>(input)
                    .ok()
                    .and_then(|input| input.get("text")?.as_str().map(str::to_owned));
                words.extend(posted);
            }
            _ => {}
        }
    }
    words.retain(|text| !text.trim().is_empty());
    words.join("\n")
}

pub(crate) fn batch(
    frames: &[Frame],
    activated: u64,
    is_person: impl Fn(&Principal) -> Result<bool, Error>,
) -> Result<Option<(String, String)>, Error> {
    let mut heard = Vec::new();
    let mut said = Vec::new();
    for frame in frames.iter().filter(|frame| frame.height >= activated) {
        match &frame.body {
            Body::Turn { said: parts, .. } => {
                let words = public_words(parts);
                if !words.is_empty() {
                    said.push(words);
                }
            }
            Body::Post { author, text } if is_person(author)? => heard.push(text.clone()),
            _ => {}
        }
    }
    if heard.is_empty() {
        return Ok(None);
    }
    Ok(Some((heard.join("\n\n"), said.join("\n\n"))))
}

fn queue(ctx: &Ctx, agent: u64, job: Job) -> Result<(), Error> {
    let number = NEXT.get(ctx, &agent)?.unwrap_or(0);
    NEXT.put(ctx, &agent, &(number + 1));
    QUEUE.put(ctx, &(agent, number), &job);
    Ok(())
}

pub(crate) fn activate(ctx: &::program::ExecCtx) {
    ACTIVATED.put(ctx, &ctx.env().height);
}

pub(crate) async fn settled(ctx: &Ctx, settled: Settled) -> Result<(), Error> {
    let thread = settled.thread;
    let Some(row) = thread_row(ctx, thread)? else {
        return Ok(());
    };
    let upto = settled_before(&row);
    let from = match MARK.get(ctx, &thread)? {
        Some(mark) => mark,
        None => first_unread(ctx, &row, upto)?,
    };
    if from >= upto {
        return Ok(());
    }
    let page = frames_from(ctx, thread, from, None)?;
    let read: Vec<Frame> = page
        .items
        .into_iter()
        .filter(|frame| frame.seq < upto)
        .collect();
    let after = read.last().map_or(upto, |frame| frame.seq + 1);
    let more = after < upto && page.next.is_some();
    let mark = match more {
        true => after,
        false => upto,
    };
    MARK.put(ctx, &thread, &mark);
    if more {
        let env = ctx.env();
        let again = Op::Settled(Settled { thread });
        ctx.schedule(env.height + 1, env.program.clone(), &again)
            .await?;
    }
    let activated = ACTIVATED.get(ctx)?.unwrap_or(0);
    let found = batch(&read, activated, |author| is_person(ctx, author, row.agent))?;
    let Some((heard, said)) = found else {
        return Ok(());
    };
    let work = Work::Harvest {
        from,
        upto: mark,
        heard,
        said,
    };
    queue(ctx, row.agent, Job { thread, work })?;
    work_on(ctx, row.agent).await
}

pub(crate) async fn work(ctx: &Ctx, agent: u64) -> Result<(), Error> {
    work_on(ctx, agent).await
}

fn claim(ctx: &Ctx, agent: u64, job: u64) -> Result<bool, Error> {
    let ours = BUSY.get(ctx, &agent)?.is_some_and(|busy| busy.job == job);
    if ours {
        let until = ctx.env().height + BUSY_FOR + 1;
        BUSY.put(ctx, &agent, &Busy { job, until });
    }
    Ok(ours)
}

async fn work_on(ctx: &Ctx, agent: u64) -> Result<(), Error> {
    let height = ctx.env().height;
    let held = BUSY
        .get(ctx, &agent)?
        .is_some_and(|busy| height <= busy.until);
    if held {
        return Ok(());
    }
    let first = QUEUE
        .scan(ctx, QUEUE.prefix_of(&agent).limit(1))?
        .into_iter()
        .next();
    let Some(((_, number), job)) = first else {
        BUSY.remove(ctx, &agent);
        return Ok(());
    };
    QUEUE.remove(ctx, &(agent, number));
    let until = height + BUSY_FOR + 1;
    BUSY.put(ctx, &agent, &Busy { job: number, until });
    let (asked, outcome) = run(ctx, agent, number, &job).await;
    let ours = BUSY
        .get(ctx, &agent)?
        .is_some_and(|busy| busy.job == number);
    if !ours {
        return Ok(());
    }
    BUSY.remove(ctx, &agent);
    let harvested = matches!(
        (&job.work, &outcome),
        (Work::Harvest { .. }, Outcome::Applied { .. })
    );
    if harvested {
        let consolidate = Job {
            thread: job.thread,
            work: Work::Consolidate,
        };
        queue(ctx, agent, consolidate)?;
    }
    let frames = match &job.work {
        Work::Harvest { from, upto, .. } => Some((*from, *upto)),
        Work::Consolidate => None,
    };
    let receipt = Receipt {
        job: number,
        thread: job.thread,
        frames,
        height: ctx.env().height,
        asked,
        outcome,
    };
    RECEIPTS.put(ctx, &(agent, number), &receipt);
    let more = !QUEUE
        .scan(ctx, QUEUE.prefix_of(&agent).limit(1))?
        .is_empty();
    if more {
        let env = ctx.env();
        ctx.schedule(env.height + 1, env.program.clone(), &Op::Work { agent })
            .await?;
    }
    Ok(())
}

fn failed(why: impl Into<String>) -> Outcome {
    Outcome::Failed { why: why.into() }
}

fn drive(
    asker: &Callback<impl Fn(&Request) -> anyhow::Result<String>>,
    graph: &mut Graph,
    work: &Work,
    now: u64,
) -> anyhow::Result<Vec<String>> {
    match work {
        Work::Harvest { heard, said, .. } => {
            let input = HarvestInput::turn(heard, said);
            harvest::run(asker, graph, &input, now).map(|applied| applied.traces)
        }
        Work::Consolidate => consolidate::auto_step(asker, graph, now),
    }
}

pub(crate) fn asked_of(graph: &Graph, work: &Work, now: u64) -> Option<Request> {
    let asked = RefCell::new(None);
    let recording = Callback(|request: &Request| {
        asked.replace(Some(request.clone()));
        Err(anyhow::Error::msg(ASKED))
    });
    let mut scratch = graph.clone();
    let _ = drive(&recording, &mut scratch, work, now);
    asked.into_inner()
}

pub(crate) fn answered(
    graph: &mut Graph,
    work: &Work,
    now: u64,
    request: &Request,
    answers: &[String],
) -> Result<Vec<String>, Replayed> {
    let round = Cell::new(0);
    let again = Cell::new(false);
    let replaying = Callback(|asked: &Request| {
        let same = asked.system == request.system
            && asked.prompt == request.prompt
            && asked.output_schema == request.output_schema
            && asked.max_tokens == request.max_tokens;
        if !same {
            return Err(anyhow::Error::msg(MOVED));
        }
        let this = round.get();
        round.set(this + 1);
        match answers.get(this) {
            Some(text) => Ok(text.clone()),
            None => {
                again.set(true);
                Err(anyhow::Error::msg(ASKED))
            }
        }
    });
    drive(&replaying, graph, work, now).map_err(|error| match again.get() {
        true => Replayed::Again,
        false => Replayed::Failed(error.to_string()),
    })
}

async fn run(ctx: &Ctx, agent: u64, number: u64, job: &Job) -> (Option<Asked>, Outcome) {
    let now = ctx.env().time / 1000;
    let graph = match crate::graph::load(ctx, agent) {
        Ok((graph, _)) => graph,
        Err(error) => return (None, failed(format!("the graph did not read: {error:?}"))),
    };
    let Some(request) = asked_of(&graph, &job.work, now) else {
        return (None, Outcome::Nothing);
    };
    let route = match crate::asking::route(ctx, job.thread) {
        Ok(route) => route,
        Err(why) => return (None, failed(why)),
    };
    let mut asked = Asked {
        service: route.service.clone(),
        model: route.model.clone(),
        sent: Vec::new(),
    };
    let mut answers = Vec::new();
    loop {
        let body = match crate::asking::put(ctx, &route, &request) {
            Ok(body) => body,
            Err(why) => return (Some(asked), failed(why)),
        };
        asked.sent.push(body);
        match crate::asking::ask(ctx, &route, body).await {
            Ok(answer) => answers.push(answer.text),
            Err(why) => return (Some(asked), failed(why)),
        }
        let (mut graph, before) = match crate::graph::load(ctx, agent) {
            Ok(loaded) => loaded,
            Err(error) => {
                let why = format!("the graph did not read: {error:?}");
                return (Some(asked), failed(why));
            }
        };
        match answered(&mut graph, &job.work, now, &request, &answers) {
            Ok(traces) => {
                crate::graph::save(ctx, agent, &before, &graph);
                return (Some(asked), Outcome::Applied { traces });
            }
            Err(Replayed::Failed(why)) => return (Some(asked), failed(why)),
            Err(Replayed::Again) => {}
        }
        let still_ours = claim(ctx, agent, number).unwrap_or(false);
        if !still_ours {
            return (Some(asked), failed(TAKEN));
        }
    }
}
