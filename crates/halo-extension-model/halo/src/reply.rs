//! How a call answers, as this node's ops: a response whole, its body the events it folded, or its
//! events a chunk at a time and then the response that ends the stream; a failure answers as one.
use abi::role::egress::http::Response;
use contract::{Answer, End, Event, Op};
use program::{Ctx, Error};

use crate::hosted;

pub(crate) struct Replying {
    id: u64,
    streamed: bool,
    seq: u64,
    held: Vec<Event>,
    whole: Vec<u8>,
}

impl Replying {
    pub(crate) fn new(id: u64, streamed: bool) -> Replying {
        Replying {
            id,
            streamed,
            seq: 0,
            held: Vec::new(),
            whole: Vec::new(),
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
        self.held.push(Event {
            id: self.id,
            seq: self.seq,
            data: lines.as_bytes().to_vec(),
        });
        self.seq += 1;
    }

    pub(crate) async fn flush(&mut self, ctx: &Ctx) -> Result<(), Error> {
        if self.held.is_empty() {
            return Ok(());
        }
        let events = std::mem::take(&mut self.held);
        hosted::submit(ctx, &Op::Events(events)).await
    }

    pub(crate) fn whole(&mut self, mut response: Response) -> Response {
        let mut body = std::mem::take(&mut self.whole);
        body.append(&mut response.body);
        response.body = body;
        response
    }

    pub(crate) async fn respond(mut self, ctx: &Ctx, response: Response) -> Result<(), Error> {
        if !self.streamed {
            let answer = Answer::Output(abi::encode(&self.whole(response)));
            return hosted::submit(
                ctx,
                &Op::Answer {
                    id: self.id,
                    answer,
                },
            )
            .await;
        }
        self.flush(ctx).await?;
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end: End::Complete(abi::encode(&response)),
        };
        hosted::submit(ctx, &end).await
    }

    pub(crate) async fn failed(self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.unanswered(ctx, Answer::Failed(reason.clone()), End::Cut(reason))
            .await
    }

    pub(crate) async fn lost(self, ctx: &Ctx, reason: String) -> Result<(), Error> {
        self.unanswered(ctx, Answer::Lost(reason.clone()), End::Lost(reason))
            .await
    }

    async fn unanswered(mut self, ctx: &Ctx, answer: Answer, end: End) -> Result<(), Error> {
        if !self.streamed {
            return hosted::submit(
                ctx,
                &Op::Answer {
                    id: self.id,
                    answer,
                },
            )
            .await;
        }
        self.flush(ctx).await?;
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end,
        };
        hosted::submit(ctx, &end).await
    }
}
