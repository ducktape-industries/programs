//! The call id and delivery survive handoff; each assignment owns one registration and its evidence. A
//! call its node lost before delivering anything, or whose login's refusal is past, is assigned again, and
//! one its account sent nothing for goes to one that has not said so of it. An end waits for its events.
use abi::open::Later;

use super::*;

pub const ASSIGNMENTS: Map<u64, AttemptState> = Map::new("assignment/");
pub(crate) const UNREACHED: Map<Key, (u64, String)> = Map::new("unreached/");
pub(super) const UNSENT: Map<u64, Vec<String>> = Map::new("unsent/");
/// The answers that are open, by the account asked and since when, so that an account's oldest is first.
pub(super) const OPEN: Set<(Key, u64, u64)> = Set::new("open-answer/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum AttemptState {
    Assigned(Assignment),
    Returned(u64),
    /// Refused on the last access. The same login can take the call once it holds another.
    Renewing(u64),
}

impl AttemptState {
    pub fn active(self) -> Option<Assignment> {
        match self {
            Self::Assigned(assignment) => Some(assignment),
            Self::Returned(_) | Self::Renewing(_) => None,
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
    /// Since when it is in `OPEN`.
    asked: Later<Option<u64>>,
}

pub(super) fn assign(ctx: &ExecCtx, call: u64, ask: &Ask) -> Result<(), Error> {
    let key = (ask.provider.clone(), ask.account.clone());
    let account = registered(&key, number(ctx, &key)?);
    let former = ASSIGNMENTS.get(ctx, &call)?;
    let previous = match former {
        None => 0,
        Some(AttemptState::Returned(turn) | AttemptState::Renewing(turn)) => turn,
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
    let since = readings::rows::revision(ctx, &key)?;
    let target = ask.head.target.split('?').next().unwrap_or_default();
    let consumes = matches!(target, model_wire::TURN | model_wire::SUMMARY);
    let asked = consumes.then_some(ctx.env().time);
    if let Some(asked) = asked {
        OPEN.insert(ctx, &(key, asked, call));
    }
    let assignment = Assignment {
        attempt,
        since,
        summary: None,
        consumes,
        ended: false,
        asked: Later(asked),
    };
    ASSIGNMENTS.put(ctx, &call, &AttemptState::Assigned(assignment));
    Ok(())
}

pub(super) fn under_way(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<contract::CallUnderWay>>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let told = OPEN.range(ctx, &page)?.try_map(|(key, _, call)| {
        Ok(Open::of(&contract::CallUnderWay {
            call,
            account: registered(&key, number(ctx, &key)?),
            asker: ASKERS.get(ctx, &call)?,
        }))
    });
    Ok(told?.into())
}

pub(crate) fn numbered(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let (calls, next) = halo_queue::open_batch(ctx, after.as_deref(), limit)?;
    for call in calls {
        let unnumbered = ASSIGNMENTS.get(ctx, &call.id)?.is_none();
        if unnumbered && let Ok(ask) = ask_of(&call) {
            assign(ctx, call.id, &ask)?;
        }
    }
    Ok(next)
}

fn open_no_more(ctx: &ExecCtx, assignment: &Assignment) {
    let Attempt { call, account, .. } = &assignment.attempt;
    if let Some(asked) = assignment.asked.0 {
        OPEN.remove(ctx, &(account.key(), asked, *call));
    }
}

/// Since when the oldest answer open of an account is.
pub(super) fn open_since(ctx: &QueryCtx, key: &Key) -> Result<Option<u64>, Error> {
    let oldest = OPEN.scan(ctx, OPEN.prefix_of(key).limit(1))?.pop();
    Ok(oldest.map(|(_, asked, _)| asked))
}

pub(super) fn returned(
    ctx: &ExecCtx,
    call: u64,
    as_state: fn(u64) -> AttemptState,
) -> Result<(), Error> {
    if let Some(AttemptState::Assigned(last)) = ASSIGNMENTS.get(ctx, &call)? {
        open_no_more(ctx, &last);
        ASSIGNMENTS.put(ctx, &call, &as_state(last.attempt.turn));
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

pub(super) fn forgotten(ctx: &ExecCtx, call: u64) -> Result<(), Error> {
    if let Some(AttemptState::Assigned(last)) = ASSIGNMENTS.get(ctx, &call)? {
        open_no_more(ctx, &last);
    }
    ASSIGNMENTS.remove(ctx, &call);
    REQUIREMENTS.remove(ctx, &call);
    ASKERS.remove(ctx, &call);
    UNSENT.remove(ctx, &call);
    own::forgotten(ctx, call)
}

fn unreached(ctx: &ExecCtx, account: &Registered, why: String) -> Result<(), Error> {
    if lapses::current(ctx, account)?.is_some() {
        UNREACHED.put(ctx, &account.key(), &(ctx.env().time, why));
    }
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

async fn heard(ctx: &Ctx, call: u64, events: Vec<Event>) -> Result<(), Error> {
    one_page(&events)?;
    if events.iter().any(|event| event.id != call) {
        return Err(invalid("a report contains events of one attempt"));
    }
    halo_queue::events_untimed(ctx, events).await
}

/// An end stands on its attempt until the events before it are all heard.
async fn ended(
    ctx: &Ctx,
    mut assignment: Assignment,
    events: u64,
    end: End,
    evidence: Evidence,
) -> Result<(), Error> {
    let id = assignment.attempt.call;
    halo_queue::end(ctx, id, events, end).await?;
    outcome(ctx, &assignment, evidence)?;
    let waits = halo_queue::call_of(ctx, id)?.is_some();
    if waits {
        assignment.ended = true;
        ASSIGNMENTS.put(ctx, &id, &AttemptState::Assigned(assignment));
    }
    Ok(())
}

/// Whether whoever asked a call would rather have its answer end where it stands. The words are its own.
pub(super) fn had_enough(ctx: &QueryCtx, call: u64) -> Result<bool, Error> {
    let open = halo_queue::call_of(ctx, call)?;
    Ok(open.is_some_and(|call| asker_trait::enough(ctx, &call.requester, call.delivery)))
}

async fn refused_access(
    ctx: &Ctx,
    attempt: Attempt,
    ask: Ask,
    why: String,
    access: Access,
) -> Result<(), Error> {
    match lapses::access_refused(ctx, &attempt.account, &why, access)? {
        lapses::Refusal::Stands => refused(ctx, attempt.call, ask, why).await,
        lapses::Refusal::RenewingEarly => {
            let id = attempt.call;
            let need = REQUIREMENTS.get(ctx, &id)?;
            returned(ctx, id, AttemptState::Renewing)?;
            halo_queue::requeue_untold(ctx, id).await?;
            enqueue_returned(ctx, ask.provider.clone(), need, ask.account, id);
            unroutable(ctx, &ask.provider).await
        }
        lapses::Refusal::IsPast => returned_undelivered(ctx, attempt.call).await,
    }
}

pub(super) async fn report(ctx: &Ctx, attempt: Attempt, report: Report) -> Result<(), Error> {
    let id = attempt.call;
    let Some(AttemptState::Assigned(assignment)) = ASSIGNMENTS.get(ctx, &id)? else {
        return Ok(());
    };
    if assignment.attempt != attempt || halo_queue::left(ctx, id)? {
        return Ok(());
    }
    let ask = this_nodes_call(ctx, id)?;
    if let Some(OwnAsk { own, .. }) = &ask.own.0 {
        own::may_land(ctx, own, &report)?;
    }
    let is_given_anew = ask.own.0.is_none() && !halo_queue::delivered(ctx, id)?;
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
    halo_queue::untimed(ctx, id).await?;
    match report {
        Report::Answer(Answer::Lost(_), evidence)
        | Report::End {
            end: End::Lost(_),
            evidence,
            ..
        } if is_given_anew => {
            outcome(ctx, &assignment, evidence)?;
            return returned_undelivered(ctx, id).await;
        }
        Report::Events(events) => heard(ctx, id, events).await?,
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
            ended(ctx, assignment, events, end, evidence).await?;
            unroutable(ctx, &ask.provider).await?;
        }
        Report::Completed {
            last,
            events,
            output,
            evidence,
        } => {
            if !last.is_empty() {
                heard(ctx, id, last).await?;
            }
            ended(ctx, assignment, events, End::Complete(output), evidence).await?;
            unroutable(ctx, &ask.provider).await?;
        }
        Report::Rested { evidence } => {
            let why = format!("whoever asked call {id} had enough of its answer");
            halo_queue::cut(ctx, id, why).await?;
            outcome(ctx, &assignment, evidence)?;
            unroutable(ctx, &ask.provider).await?;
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
            lapses::account_refused(ctx, &attempt.account, &why)?;
            return refused(ctx, id, ask, why).await;
        }
        Report::RefusedAccess { why, ends } => {
            return refused_access(ctx, attempt, ask, why, Access::Until(ends)).await;
        }
        Report::RefusedRenewal { why, number } => {
            return refused_access(ctx, attempt, ask, why, Access::Renewal(number)).await;
        }
        Report::Unsent { why, gone } => {
            match gone {
                true => lapses::account_gone(ctx, &attempt.account, &why)?,
                false => unreached(ctx, &attempt.account, why.clone())?,
            }
            return unsent(ctx, id, ask, why).await;
        }
    }
    if halo_queue::call_of(ctx, id)?.is_none() {
        forgotten(ctx, id)?;
    }
    Ok(())
}
