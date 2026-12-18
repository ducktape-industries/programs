//! How a call answers, as this node's ops, each landed so the run knows what applied: a response
//! whole, or its events a batch at a time while the next chunk is read and then the end that names
//! the events that landed; a failure answers as one, on the same state.
use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::Poll;

use abi::role::halo::http::Response;
use contract::{Answer, Attempt, End, Event, Evidence, Op, Report, Use};
use program::{Ctx, Error};

use crate::hosted;

type Landing = Pin<Box<dyn Future<Output = Result<Vec<u8>, Error>>>>;

pub(crate) struct Replying {
    pub(crate) attempt: Attempt,
    pub(crate) summary: Option<String>,
    pub(crate) evidence: Evidence,
    streamed: bool,
    seq: u64,
    landed: u64,
    held: VecDeque<Event>,
    whole: Vec<u8>,
    landing: Option<(Landing, u64)>,
}

enum Heard {
    Read(Result<Option<Vec<u8>>, Error>),
    Landed(Result<Vec<u8>, Error>),
}

impl Replying {
    pub(crate) fn new(attempt: Attempt, streamed: bool) -> Replying {
        Replying {
            attempt,
            summary: None,
            evidence: Evidence::default(),
            streamed,
            seq: 0,
            landed: 0,
            held: VecDeque::new(),
            whole: Vec::new(),
            landing: None,
        }
    }

    pub(crate) fn event(&mut self, lines: &str) {
        if !self.streamed {
            if !lines.starts_with(':') {
                self.whole.extend_from_slice(lines.as_bytes());
            }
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

    pub(crate) fn ended(&self, end: End) -> Op {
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

    fn heard_landing(&mut self, landed: Result<Vec<u8>, Error>) -> Result<(), Error> {
        let through = self.landing.take().map(|(_, through)| through);
        landed?;
        if let Some(through) = through {
            self.landed_through(through);
        }
        Ok(())
    }

    pub(crate) async fn next(&mut self, ctx: &Ctx, stream: u64) -> Result<Option<Vec<u8>>, Error> {
        self.land_held(ctx);
        let mut reading = pin!(hosted::next(ctx, stream));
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

    async fn settled(&mut self, ctx: &Ctx) -> Result<(), Error> {
        if let Some((landing, through)) = self.landing.take() {
            landing.await?;
            self.landed_through(through);
        }
        while let Some((events, through)) = self.batch() {
            hosted::land(ctx, &events).await?;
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
        if !self.streamed {
            let answer = Answer::Output(abi::encode(&self.whole(response)));
            let whole = self.report(Report::Answer(answer, self.evidence.clone()));
            return hosted::land(ctx, &whole).await.map(drop);
        }
        self.settled(ctx).await?;
        let end = self.ended(End::Complete(abi::encode(&response)));
        hosted::land(ctx, &end).await.map(drop)
    }

    pub(crate) async fn failed(&mut self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.unanswered(ctx, Answer::Failed(reason.clone()), End::Cut(reason))
            .await
    }

    pub(crate) async fn lost(&mut self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.evidence.outcome = Use::Unconfirmed;
        self.evidence.at = ctx.env().time;
        self.unanswered(ctx, Answer::Lost(reason.clone()), End::Lost(reason))
            .await
    }

    async fn unanswered(&mut self, ctx: &Ctx, answer: Answer, end: End) -> Result<(), Error> {
        if !self.streamed {
            let unanswered = self.report(Report::Answer(answer, self.evidence.clone()));
            return hosted::land(ctx, &unanswered).await.map(drop);
        }
        if let Some((landing, through)) = self.landing.take() {
            let applied = landing.await.is_ok();
            if applied {
                self.landed_through(through);
            }
        }
        let end = self.ended(end);
        hosted::land(ctx, &end).await.map(drop)
    }
}
