//! Sends what one verb of one request means: its op and approvals' record of it as one op kept all
//! or none, so a request is never left waiting for an op that already ran. Where the two must go
//! apart, an op that ran without its record is told as that, and only the record is sent again.
use abi::bulk;
use approvals_contract::{LinkAction, LinkOp};
use view::methods::{BulkStep, Bulked, Call, NamedSubmit, OpBulk, Submitted, refusal};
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
}

pub(crate) type Sent = Result<(), Stop>;

impl Stop {
    fn at(stands: Stands, why: impl Into<String>) -> Stop {
        Stop {
            stands,
            step: None,
            why: why.into(),
        }
    }

    pub(crate) fn refused(refused: &Error) -> Stop {
        match refused.code == refusal::NEEDS_GESTURE {
            true => Stop::at(Stands::NeedsPress, words::NEEDS_PRESS),
            false => Stop::at(Stands::Refused, design::sentence(refused)),
        }
    }

    fn unknown() -> Stop {
        Stop::at(Stands::Unknown, words::IN_DOUBT)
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
    held: Option<Stands>,
) -> Sent {
    let ran = held == Some(Stands::Unrecorded);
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
    let offered = offered.map_err(|refused| stays(Stop::refused(&refused)))?;
    let action = offered.iter().find(|action| action.label == verb.label());
    let gone = || stays(Stop::at(Stands::Refused, words::WAITS_NO_MORE));
    act(host, action.ok_or_else(gone)?, held).await
}

pub(crate) async fn act(host: &Host, action: &LinkAction, held: Option<Stands>) -> Sent {
    if held == Some(Stands::Unrecorded) {
        return record(host, action.sends.get(1..).unwrap_or_default()).await;
    }
    match action.sends.as_slice() {
        [one] if one.program == bulk::PROGRAM => match abi::decode::<bulk::Bulk>(&one.op) {
            Ok(held) => {
                let steps = held.steps.into_iter().map(|step| BulkStep {
                    target: step.target,
                    body: step.payload,
                    fills: Vec::new(),
                });
                told(host.ask::<OpBulk>(steps.collect()).await)
            }
            Err(unread) => Err(Stop::at(Stands::Refused, unread.to_string())),
        },
        [_] => in_turn(host, &action.sends).await,
        several => {
            let steps = several.iter().map(|send| BulkStep {
                target: send.program.clone(),
                body: send.op.clone(),
                fills: Vec::new(),
            });
            match host.ask::<OpBulk>(steps.collect()).await {
                Ok(Bulked::Refused { refusal, .. }) if waits_on_another(&refusal) => {
                    in_turn(host, several).await
                }
                answered => told(answered),
            }
        }
    }
}

fn waits_on_another(refusal: &Error) -> bool {
    refusal.code == error::code::UNSUPPORTED
}

fn told(answered: Result<Bulked, Error>) -> Sent {
    match answered {
        Ok(Bulked::Applied { .. }) => Ok(()),
        Ok(Bulked::Refused { step, refusal, .. }) => Err(refused_at(step, &refusal)),
        Ok(Bulked::InDoubt { .. }) => Err(Stop::unknown()),
        Err(refused) => Err(Stop::refused(&refused)),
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

async fn in_turn(host: &Host, sends: &[LinkOp]) -> Sent {
    let Some((op, records)) = sends.split_first() else {
        return Ok(());
    };
    alone(host, op).await?;
    record(host, records).await
}

async fn record(host: &Host, records: &[LinkOp]) -> Sent {
    for send in records {
        alone(host, send).await.map_err(Stop::unrecorded)?;
    }
    Ok(())
}

async fn alone(host: &Host, send: &LinkOp) -> Sent {
    let call = Call {
        target: send.program.clone(),
        body: send.op.clone(),
    };
    match host.ask::<NamedSubmit>(call).await {
        Ok(Submitted::Applied { .. }) => Ok(()),
        Ok(Submitted::Refused { refusal, .. }) => Err(Stop::refused(&refusal)),
        Ok(Submitted::InDoubt { .. }) => Err(Stop::unknown()),
        Err(refused) => Err(Stop::refused(&refused)),
    }
}
