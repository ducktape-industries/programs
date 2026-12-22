//! The call id and delivery survive handoff. Each assignment owns one registration and its start
//! revision. Evidence is final even if delivery waits for earlier events.
//! A call its node lost before delivering anything is assigned again, never ended lost.
//! A complete end may wait for its events; its node's break or loss takes that end's place.
use super::*;

pub const ASSIGNMENTS: Map<u64, AttemptState> = Map::new("assignment/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum AttemptState {
    Assigned(Assignment),
    Returned(u64),
}

impl AttemptState {
    pub fn active(self) -> Option<Assignment> {
        match self {
            Self::Assigned(assignment) => Some(assignment),
            Self::Returned(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Assignment {
    pub attempt: Attempt,
    pub since: u64,
    pub summary: Option<String>,
    ended: bool,
    consumes: bool,
}

pub(super) fn assign(ctx: &ExecCtx, call: u64, ask: &Ask) -> Result<(), Error> {
    let key = (ask.provider.clone(), ask.account.clone());
    let account = registered(&key, number(ctx, &key)?);
    let former = ASSIGNMENTS.get(ctx, &call)?;
    let previous = match former {
        None => 0,
        Some(AttemptState::Returned(turn)) => turn,
        Some(AttemptState::Assigned(_)) => return Err(wrong_state("call already assigned")),
    };
    let turn = previous
        .checked_add(1)
        .ok_or_else(|| wrong_state("no further assignment number remains"))?;
    let attempt = Attempt {
        call,
        turn,
        account,
    };
    let since = readings::revision(ctx, &key)?;
    let target = ask.head.target.split('?').next().unwrap_or_default();
    let consumes = matches!(target, model_wire::TURN | model_wire::SUMMARY);
    let assignment = Assignment {
        attempt,
        since,
        summary: None,
        consumes,
        ended: false,
    };
    ASSIGNMENTS.put(ctx, &call, &AttemptState::Assigned(assignment));
    Ok(())
}

pub(super) fn returned(ctx: &ExecCtx, call: u64) -> Result<(), Error> {
    if let Some(AttemptState::Assigned(last)) = ASSIGNMENTS.get(ctx, &call)? {
        ASSIGNMENTS.put(ctx, &call, &AttemptState::Returned(last.attempt.turn));
    }
    Ok(())
}

pub(super) fn interrupted(ctx: &ExecCtx, call: u64) -> Result<(), Error> {
    if let Some(AttemptState::Assigned(assignment)) = ASSIGNMENTS.get(ctx, &call)?
        && assignment.consumes
        && !assignment.ended
    {
        let evidence = Evidence {
            outcome: Use::Unconfirmed,
            at: ctx.env().time,
            windows: Vec::new(),
        };
        readings::heard(ctx, &assignment, evidence, None)?;
    }
    Ok(())
}

pub(super) fn numbered(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(ASSIGNMENTS.get(ctx, &id)?.is_some())
}

pub(super) fn lapsed(ctx: &ExecCtx, account: &Registered, why: &str) -> Result<(), Error> {
    let key = account.key();
    if number(ctx, &key)? != account.number {
        return Ok(());
    }
    let Some(mut current) = ACCOUNTS.get(ctx, &key)? else {
        return Ok(());
    };
    current.state = State::Lapsed(why.to_owned());
    CHECKS.remove(ctx, &(current.node.clone(), key.clone()));
    RENEWALS.remove(ctx, &key);
    ACCOUNTS.put(ctx, &key, &current);
    Ok(())
}

fn outcome(ctx: &ExecCtx, assignment: &Assignment, mut evidence: Evidence) -> Result<(), Error> {
    if assignment.ended {
        return Ok(());
    }
    if !assignment.consumes && matches!(evidence.outcome, Use::Completed | Use::Unconfirmed) {
        evidence.outcome = Use::None;
    }
    readings::heard(ctx, assignment, evidence, None)
}

pub(super) async fn report(ctx: &Ctx, attempt: Attempt, report: Report) -> Result<(), Error> {
    let id = attempt.call;
    let Some(AttemptState::Assigned(mut assignment)) = ASSIGNMENTS.get(ctx, &id)? else {
        return Ok(());
    };
    if assignment.attempt != attempt || halo_queue::left(ctx, id)? {
        return Ok(());
    }
    let ask = this_nodes_call(ctx, id)?;
    let settles_a_waiting_end = matches!(
        report,
        Report::Events(_)
            | Report::End {
                end: End::Cut(_) | End::Lost(_),
                ..
            }
    );
    if assignment.ended && !settles_a_waiting_end {
        return Ok(());
    }
    match report {
        Report::Answer(Answer::Lost(_), evidence)
        | Report::End {
            end: End::Lost(_),
            evidence,
            ..
        } if !halo_queue::delivered(ctx, id)? => {
            outcome(ctx, &assignment, evidence)?;
            return returned_undelivered(ctx, id).await;
        }
        Report::Events(events) => {
            one_page(&events)?;
            if events.iter().any(|event| event.id != id) {
                return Err(invalid("a report contains events of one attempt"));
            }
            halo_queue::events(ctx, events, |id| Op::Expire { id }).await?;
        }
        Report::Answer(answer, evidence) => {
            halo_queue::answer(ctx, id, answer).await?;
            outcome(ctx, &assignment, evidence)?;
            unroutable(ctx, &ask.provider).await?;
        }
        Report::End {
            events,
            end,
            evidence,
        } => {
            halo_queue::end(ctx, id, events, end).await?;
            outcome(ctx, &assignment, evidence)?;
            unroutable(ctx, &ask.provider).await?;
            if halo_queue::call_of(ctx, id)?.is_some() {
                assignment.ended = true;
                ASSIGNMENTS.put(ctx, &id, &AttemptState::Assigned(assignment));
                return Ok(());
            }
        }
        Report::Limited { until, evidence } => {
            let refusal = Some((until.unwrap_or(u64::MAX), None));
            readings::heard(ctx, &assignment, evidence, refusal)?;
            return limited(ctx, id, ask).await;
        }
        Report::LimitedBy {
            until,
            limit,
            evidence,
        } => {
            let refusal = Some((until.unwrap_or(u64::MAX), Some(limit)));
            readings::heard(ctx, &assignment, evidence, refusal)?;
            return limited(ctx, id, ask).await;
        }
        Report::Refused { why } => {
            lapsed(ctx, &attempt.account, &why)?;
            return refused(ctx, id, ask, why).await;
        }
    }
    if halo_queue::call_of(ctx, id)?.is_none() {
        ASSIGNMENTS.remove(ctx, &id);
        REQUIREMENTS.remove(ctx, &id);
    }
    Ok(())
}
