//! How a call answers, as this node's ops, each landed so the run knows what applied: a response
//! whole, or its events a batch at a time while the next chunk is read and then the rest at once,
//! which the chain puts in order, the last of them in one op with the end; a failure ends at the
//! events that landed. An asker that wants only what it acts on has the rest held here until then,
//! or until the end, and what is held as an answer breaks off lands before its end, so what was
//! said stays on the chain. Words are held only while they are heard as they form: a node that
//! refuses to say them, as one whose halo has no feeds does, lands them as they come.
use std::collections::{BTreeSet, VecDeque};
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::Poll;

use abi::role::halo::http::Response;
use contract::{Answer, Attempt, End, Event, Evidence, Op, Report, Use};
use model_wire::forming::{self, Forming, Hears, Lands};
use model_wire::{Block, sse};
use program::{Ctx, Error};

use crate::hosted;
use crate::speaking::Speaking;

type Landing = Pin<Box<dyn Future<Output = Result<Vec<u8>, Error>>>>;

pub(crate) struct Replying {
    pub(crate) attempt: Attempt,
    pub(crate) evidence: Evidence,
    streamed: bool,
    seq: u64,
    landed: u64,
    held: VecDeque<Event>,
    whole: Vec<u8>,
    landing: Option<(Landing, u64)>,
    holding: Option<Holding>,
    speaking: Option<Speaking>,
}

/// The events an asker does not act on yet: it takes them with the call of a tool whose end is what
/// it acts on, and at the answer's end needs the last reply alone, which says all of them again.
#[derive(Default)]
struct Holding {
    events: VecDeque<model_wire::Event>,
    calls: BTreeSet<u64>,
}

impl Holding {
    fn heard(&mut self, event: model_wire::Event) -> VecDeque<model_wire::Event> {
        if let model_wire::Event::Block {
            index,
            block: Block::ToolUse { .. },
        } = &event
        {
            self.calls.insert(*index);
        }
        let ends_a_call =
            matches!(&event, model_wire::Event::End { index } if self.calls.remove(index));
        forming::joined(&mut self.events, event);
        match ends_a_call {
            true => std::mem::take(&mut self.events),
            false => VecDeque::new(),
        }
    }

    fn last(mut self) -> VecDeque<model_wire::Event> {
        match self.events.pop_back() {
            Some(reply @ model_wire::Event::Reply(_)) => [reply].into(),
            last => {
                self.events.extend(last);
                self.events
            }
        }
    }
}

enum Heard {
    Read(Result<Option<Vec<u8>>, Error>),
    Landed(Result<Vec<u8>, Error>),
}

impl Replying {
    pub(crate) fn new(attempt: Attempt, streamed: bool) -> Replying {
        Replying {
            attempt,
            evidence: Evidence::default(),
            streamed,
            seq: 0,
            landed: 0,
            held: VecDeque::new(),
            whole: Vec::new(),
            landing: None,
            holding: None,
            speaking: None,
        }
    }

    pub(crate) fn forms(&mut self, forming: Forming) {
        self.holding = (forming.lands == Lands::Whole).then(Holding::default);
        self.speaking = (forming.hears != Hears::Nobody).then(|| Speaking::new(&self.attempt));
    }

    pub(crate) fn heard(&mut self, event: model_wire::Event) {
        if let Some(speaking) = &mut self.speaking {
            speaking.heard(&event);
        }
        let due = match &mut self.holding {
            Some(holding) => holding.heard(event),
            None => [event].into(),
        };
        for event in &due {
            self.event(&sse(event));
        }
    }

    fn holds_no_more(&mut self, left: impl FnOnce(Holding) -> VecDeque<model_wire::Event>) {
        for event in self.holding.take().map(left).iter().flatten() {
            self.event(&sse(event));
        }
    }

    pub(crate) fn event(&mut self, lines: &str) {
        if !self.streamed {
            self.whole.extend_from_slice(lines.as_bytes());
            return;
        }
        let lines = lines.strip_suffix('\n').unwrap_or(lines);
        self.held.push_back(Event {
            id: self.attempt.call,
            seq: self.seq,
            data: lines.as_bytes().to_vec(),
        });
        self.seq += 1;
    }

    pub(crate) fn batch(&mut self) -> Option<(Op, u64)> {
        if self.held.is_empty() {
            return None;
        }
        let count = self.held.len().min(abi::role::halo::MAX_PAGE as usize);
        let events = self.held.drain(..count).collect();
        let through = self.seq - self.held.len() as u64;
        Some((self.report(Report::Events(events)), through))
    }

    pub(crate) fn landed_through(&mut self, through: u64) {
        self.landed = through;
    }

    pub(crate) fn broken(&self, end: End) -> Op {
        self.report(Report::End {
            events: self.landed,
            end,
            evidence: self.evidence.clone(),
        })
    }

    pub(crate) fn report(&self, report: Report) -> Op {
        Op::Report {
            attempt: self.attempt.clone(),
            report,
        }
    }

    fn land_held(&mut self, ctx: &Ctx) {
        if self.landing.is_some() {
            return;
        }
        if let Some((events, through)) = self.batch() {
            self.landing = Some((Box::pin(hosted::land(ctx, &events)), through));
        }
    }

    /// Nothing follows events that did not land: the chain would wait for them before what came after.
    fn heard_landing(&mut self, landed: Result<Vec<u8>, Error>) -> Result<(), Error> {
        let through = self.landing.take().map(|(_, through)| through);
        if let Err(error) = landed {
            self.held.clear();
            self.holding = None;
            return Err(error);
        }
        if let Some(through) = through {
            self.landed_through(through);
        }
        Ok(())
    }

    async fn say(&mut self, ctx: &Ctx) {
        let Some(speaking) = &mut self.speaking else {
            return;
        };
        if speaking.said(ctx).await.is_err() {
            self.speaking = None;
            self.holds_no_more(|holding| holding.events);
        }
    }

    pub(crate) async fn next(&mut self, ctx: &Ctx, stream: u64) -> Result<Option<Vec<u8>>, Error> {
        self.say(ctx).await;
        self.land_held(ctx);
        let mut reading = pin!(ctx.http_next(stream));
        loop {
            let heard = poll_fn(|context| {
                let landing = match self.landing.as_mut() {
                    Some((landing, _)) => landing.as_mut().poll(context),
                    None => Poll::Pending,
                };
                match landing {
                    Poll::Ready(landed) => Poll::Ready(Heard::Landed(landed)),
                    Poll::Pending => reading.as_mut().poll(context).map(Heard::Read),
                }
            })
            .await;
            match heard {
                Heard::Read(read) => return read,
                Heard::Landed(landed) => {
                    self.heard_landing(landed)?;
                    self.land_held(ctx);
                }
            }
        }
    }

    pub(crate) fn completed(&mut self, response: &Response) -> (Vec<(Op, u64)>, Op) {
        let mut before = Vec::new();
        while self.held.len() > abi::role::halo::MAX_PAGE as usize {
            before.extend(self.batch());
        }
        let completed = Report::Completed {
            last: self.held.drain(..).collect(),
            events: self.seq,
            output: abi::encode(response),
            evidence: self.evidence.clone(),
        };
        (before, self.report(completed))
    }

    pub(crate) fn landed_in_order(
        &mut self,
        landed: impl IntoIterator<Item = (Result<Vec<u8>, Error>, u64)>,
    ) -> Result<(), Error> {
        for (landed, through) in landed {
            landed?;
            self.landed_through(through);
        }
        Ok(())
    }

    pub(crate) fn whole(&mut self, mut response: Response) -> Response {
        let mut body = std::mem::take(&mut self.whole);
        body.append(&mut response.body);
        response.body = body;
        response
    }

    pub(crate) async fn respond(&mut self, ctx: &Ctx, response: Response) -> Result<(), Error> {
        self.holds_no_more(Holding::last);
        if !self.streamed {
            let answer = Answer::Output(abi::encode(&self.whole(response)));
            let whole = self.report(Report::Answer(answer, self.evidence.clone()));
            return hosted::land(ctx, &whole).await.map(drop);
        }
        let (before, end) = self.completed(&response);
        let mut landings: Vec<(Landing, u64)> = self.landing.take().into_iter().collect();
        for (events, through) in before {
            landings.push((Box::pin(hosted::land(ctx, &events)), through));
        }
        landings.push((Box::pin(hosted::land(ctx, &end)), self.seq));
        let (landings, through): (Vec<Landing>, Vec<u64>) = landings.into_iter().unzip();
        let landed = program::all(landings).await;
        self.landed_in_order(landed.into_iter().zip(through))
    }

    pub(crate) async fn failed(&mut self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.unanswered(ctx, Answer::Failed(reason.clone()), End::Cut(reason))
            .await
    }

    fn unconfirmed(&mut self, ctx: &Ctx) {
        self.evidence.outcome = Use::Unconfirmed;
        self.evidence.at = ctx.env().time;
    }

    pub(crate) async fn broke(&mut self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.unconfirmed(ctx);
        self.failed(ctx, reason).await
    }

    pub(crate) async fn lost(&mut self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.unconfirmed(ctx);
        self.unanswered(ctx, Answer::Lost(reason.clone()), End::Lost(reason))
            .await
    }

    async fn unanswered(&mut self, ctx: &Ctx, answer: Answer, end: End) -> Result<(), Error> {
        if !self.streamed {
            let unanswered = self.report(Report::Answer(answer, self.evidence.clone()));
            return hosted::land(ctx, &unanswered).await.map(drop);
        }
        if let Some((landing, _)) = self.landing.as_mut() {
            let landed = landing.await;
            drop(self.heard_landing(landed));
        }
        self.held_landed(ctx).await;
        let end = self.broken(end);
        hosted::land(ctx, &end).await.map(drop)
    }

    async fn held_landed(&mut self, ctx: &Ctx) {
        self.holds_no_more(|holding| holding.events);
        while let Some((events, through)) = self.batch() {
            if hosted::land(ctx, &events).await.is_err() {
                return;
            }
            self.landed_through(through);
        }
    }
}
