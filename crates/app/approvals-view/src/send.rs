//! Sends what one verb of one request means: its op and approvals' record of it as one op kept all
//! or none, so a request is never left waiting for an op that already ran. Where the two must go
//! apart, an op that ran without its record is told as that, and only the record is sent again.
use abi::bulk::Bulk;
use approvals_contract::{Answered, LinkAction, LinkOp, State};
use view::bulk;
use view::host::{Ended, did_not_go};
use view::methods::{BulkStep, Bulked, Call, NamedSubmit, Submitted, refusal};
use view::prelude::*;

use crate::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    Approve,
    Decline,
}

impl Verb {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Verb::Approve => approvals_contract::APPROVE,
            Verb::Decline => approvals_contract::DECLINE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stands {
    Refused,
    NeedsPress,
    Unrecorded,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) stands: Stands,
    pub(crate) step: Option<usize>,
    pub(crate) why: String,
    pub(crate) in_turn: bool,
    pub(crate) did_not_go: bool,
}

/// How a request ended before the reader's answer reached it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    Answered { by: u64, answered: Answered },
    TakenBack { by: u64 },
    Passed { refused: Option<String> },
}

/// Whether the request still waited as the reader's answer came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Came {
    InTime,
    TooLate(Over),
}

pub(crate) type Sent = Result<Came, Stop>;

impl Stop {
    fn at(stands: Stands, why: impl Into<String>) -> Stop {
        Stop {
            stands,
            step: None,
            why: why.into(),
            in_turn: false,
            did_not_go: stands != Stands::Unknown,
        }
    }

    pub(crate) fn refused(refused: &Error) -> Stop {
        match refused.code == refusal::NEEDS_GESTURE {
            true => Stop::at(Stands::NeedsPress, words::NEEDS_PRESS),
            false => Stop {
                did_not_go: did_not_go(refused),
                ..Stop::at(Stands::Refused, design::sentence(refused))
            },
        }
    }

    fn has_run(&self) -> bool {
        self.stands == Stands::Unrecorded
    }

    fn unrecorded(self) -> Stop {
        Stop::at(Stands::Unrecorded, words::ran_unrecorded(&self.why))
    }
}

pub(crate) async fn answer(
    host: &Host,
    reader: u64,
    n: u64,
    verb: Verb,
    held: Option<&Stop>,
) -> Sent {
    let ran = held.is_some_and(Stop::has_run);
    let stays = |stop: Stop| match ran {
        true => stop.unrecorded(),
        false => stop,
    };
    if matches!((ran, verb), (true, Verb::Decline)) {
        return Err(Stop::at(Stands::Unrecorded, words::ALREADY_RAN));
    }
    let path = vec![n.to_string()];
    let offered = host.query(approvals_contract::ask::LinkActions { path, reader });
    let offered = offered.await;
    let unread = |refused| stays(Stop::at(Stands::Refused, design::sentence(&refused)));
    let offered = offered.map_err(unread)?;
    let action = offered.iter().find(|action| action.label == verb.label());
    let Some(action) = action else {
        let gone = stays(Stop::at(Stands::Refused, words::WAITS_NO_MORE));
        return unless_over(host, reader, n, gone).await;
    };
    act(host, Some(reader), n, action, held).await
}

/// Sends the action, by itself or in turn where the network takes no bulk; the view says how it ended
/// to the hand, once for all it sent.
pub(crate) async fn act(
    host: &Host,
    reader: Option<u64>,
    n: u64,
    action: &LinkAction,
    held: Option<&Stop>,
) -> Sent {
    match (send(host, action, held).await, reader) {
        (Ok(()), _) => Ok(Came::InTime),
        (Err(stop), Some(reader)) => unless_over(host, reader, n, stop).await,
        (Err(stop), None) => Err(stop),
    }
}

async fn unless_over(host: &Host, reader: u64, n: u64, stop: Stop) -> Sent {
    if stop.stands != Stands::Refused {
        return Err(stop);
    }
    match over(host, reader, n).await {
        Some(over) => Ok(Came::TooLate(over)),
        None => Err(stop),
    }
}

async fn over(host: &Host, reader: u64, n: u64) -> Option<Over> {
    let asked = approvals_contract::ask::Approval { n };
    let approval = host.query(asked).await.ok()??;
    let own = approval.answers.iter().find(|answer| answer.by == reader);
    let told = match approval.state {
        State::Withdrawn => {
            return Some(Over::TakenBack { by: approval.asker });
        }
        State::Decided { refused } => return Some(Over::Passed { refused }),
        State::Closed => own.or(approval.answers.last()),
        State::Open => own,
    };
    told.map(|answer| Over::Answered {
        by: answer.by,
        answered: answer.answered.clone(),
    })
}

async fn send(host: &Host, action: &LinkAction, held: Option<&Stop>) -> Result<(), Stop> {
    let host = &host.unfelt();
    if held.is_some_and(Stop::has_run) {
        return record(host, action.sends.get(1..).unwrap_or_default()).await;
    }
    match action.sends.as_slice() {
        [one] if one.program == abi::bulk::PROGRAM => match abi::decode::<Bulk>(&one.op) {
            Ok(held) => {
                let steps = held.steps.into_iter().map(|step| BulkStep {
                    target: step.target,
                    body: step.payload,
                    fills: Vec::new(),
                });
                told(host, bulk::send(host, steps.collect()).await).await
            }
            Err(unread) => Err(Stop::at(Stands::Refused, unread.to_string())),
        },
        [_] => in_turn(host, &action.sends).await,
        several if held.is_some_and(|held| held.in_turn) => in_turn(host, several).await,
        several => {
            let steps = several.iter().map(|send| BulkStep {
                target: send.program.clone(),
                body: send.op.clone(),
                fills: Vec::new(),
            });
            match bulk::send(host, steps.collect()).await {
                Ok(Bulked::Refused { refusal, .. }) if waits_on_another(&refusal) => {
                    in_turn(host, several).await
                }
                Err(refusal) if bulk::is_not_run_here(&refusal) => in_turn(host, several).await,
                answered => told(host, answered).await,
            }
        }
    }
}

fn waits_on_another(refusal: &Error) -> bool {
    refusal.code == error::code::UNSUPPORTED
}

async fn told(host: &Host, answered: Result<Bulked, Error>) -> Result<(), Stop> {
    let answered = match answered {
        Ok(Bulked::Applied { .. }) => return Ok(()),
        Ok(Bulked::Refused { step, refusal, .. }) => return Err(refused_at(step, &refusal)),
        Ok(Bulked::InDoubt { frame, until }) => Ok(Submitted::InDoubt { frame, until }),
        Err(refused) => Err(refused),
    };
    stood(host.ended(approvals_contract::PROGRAM, answered).await)
}

fn stood(ended: Ended) -> Result<(), Stop> {
    match &ended {
        Ended::Applied(_) => Ok(()),
        Ended::Refused(refused) | Ended::Unsent(refused) => Err(Stop::refused(refused)),
        Ended::Lost => {
            let why = design::ended(&ended).unwrap_or_default();
            Err(Stop::at(Stands::Refused, why))
        }
        Ended::Unknown => Err(Stop::at(Stands::Unknown, words::IN_DOUBT)),
    }
}

fn refused_at(step: u32, refusal: &Error) -> Stop {
    let named = format!("step {step}: ");
    let message = &refusal.message;
    let own = message.strip_prefix(&named).unwrap_or(message);
    Stop {
        step: usize::try_from(step).ok(),
        ..Stop::refused(&Error::new(&refusal.code, own))
    }
}

async fn in_turn(host: &Host, sends: &[LinkOp]) -> Result<(), Stop> {
    let Some((op, records)) = sends.split_first() else {
        return Ok(());
    };
    let stays_in_turn = |stop| Stop {
        in_turn: true,
        ..stop
    };
    alone(host, op).await.map_err(stays_in_turn)?;
    record(host, records).await
}

async fn record(host: &Host, records: &[LinkOp]) -> Result<(), Stop> {
    for send in records {
        alone(host, send).await.map_err(Stop::unrecorded)?;
    }
    Ok(())
}

async fn alone(host: &Host, send: &LinkOp) -> Result<(), Stop> {
    let call = Call {
        target: send.program.clone(),
        body: send.op.clone(),
    };
    let answered = host.ask::<NamedSubmit>(call).await;
    stood(host.ended(&send.program, answered).await)
}
