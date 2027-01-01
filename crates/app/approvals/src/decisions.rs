//! The words belong to one number forever. Only an unanswered question carries its wait
//! (both the end of its callers' work and the status at each older link) to new words.
mod talk;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use identity_role::in_person;
use scheduler_role::again_next_block;

use crate::rules::{self, found};
use crate::state::{AGAIN, APPROVALS, FIRST, LATEST, WAITING};
use crate::{AccountNumber, Decision, DecisionAnswer, Op, Request, Response, State, Subject, Undo};
pub(crate) use talk::{forget, heard, title};

fn required(name: &str, value: &str) -> Result<(), Error> {
    if value.trim().is_empty() {
        return Err(invalid(format!(
            "give {name}: the person must be able to decide without opening anything else"
        )));
    }
    Ok(())
}

fn complete(asks: &str, decision: &Decision) -> Result<(), Error> {
    required("asks, the question", asks)?;
    if asks.contains(['\n', '\r']) {
        return Err(invalid(
            "put the question on one line and its details in the points",
        ));
    }
    if decision.points.is_empty() {
        return Err(invalid("give one point for each choice"));
    }
    for point in &decision.points {
        let needs_own_question = point.asks.is_some() || decision.points.len() > 1;
        if needs_own_question {
            required(
                "asks, this point's own question",
                point.asks.as_deref().unwrap_or_default(),
            )?;
        }
        required("today, what happens now", &point.today)?;
        required("yes.says, the button for yes", &point.yes.says)?;
        required("yes.does, what changes with a yes", &point.yes.does)?;
        required("no.says, the button for no", &point.no.says)?;
        required("no.does, what a no leaves", &point.no.does)?;
        required("why you recommend this answer", &point.why)?;
        if let Some(costs) = &point.costs {
            required("costs, or leave it out", costs)?;
        }
        match &point.undo {
            Undo::Can { how } => required("how to undo a yes", how)?,
            Undo::Cannot { why } => required("why a yes can't be undone", why)?,
        }
        for picture in &point.pictures {
            required("the picture's path", &picture.path)?;
            required("alt, what the picture shows", &picture.alt)?;
        }
    }
    Ok(())
}

pub(crate) fn ask(
    ctx: &ExecCtx,
    asks: String,
    decision: Decision,
    signers: Vec<AccountNumber>,
    from: String,
) -> Result<(), Error> {
    in_person(ctx)?;
    complete(&asks, &decision)?;
    let target = Subject::Decision(decision);
    crate::reads::somebody_signs(ctx, &target, &signers)?;
    rules::open(ctx, target, asks, signers, Some(from)).map(drop)
}

pub(crate) fn register(
    ctx: &ExecCtx,
    n: u64,
    origin: &str,
    decision: &Decision,
    signers: &[AccountNumber],
) -> Result<(), Error> {
    let places = talk::places(ctx, origin, &decision.about)?;
    if let Some(old) = decision.instead_of {
        replace(ctx, old, n, signers, &places)?;
    }
    talk::listen(ctx, n, signers, &places)
}

fn replace(
    ctx: &ExecCtx,
    old: u64,
    new: u64,
    signers: &[u64],
    places: &talk::Places,
) -> Result<(), Error> {
    let mut before = original(ctx, old)?;
    if before.asker != ctx.sender_account()? {
        return Err(unauthorized(format!(
            "only account {} can ask decision {old} again; hand it your question",
            before.asker
        )));
    }
    if before.state == State::Open {
        if before.signers.iter().any(|who| !signers.contains(who)) {
            return Err(invalid(format!(
                "include everyone still waiting on {old}; to ask different people withdraw it first"
            )));
        }
        if !talk::same_work(ctx, old, places)? {
            return Err(invalid(
                "a replacement must be about the same work; withdraw the old decision and ask separately",
            ));
        }
        let first = first(ctx, old)?;
        FIRST.put(ctx, &new, &first);
        LATEST.put(ctx, &first, &new);
        rules::stop_waiting(ctx, &before)?;
        before.state = State::Closed;
        APPROVALS.put(ctx, &old, &before);
    } else if !matches!(
        before.answers.last().map(|a| &a.answered),
        Some(Response::Said { .. } | Response::Wrote { .. })
    ) {
        return Err(wrong_state(format!(
            "decision {old} is over; only an answer in words can be taken up again"
        )));
    }
    AGAIN.put(ctx, &old, &new);
    Ok(())
}

pub(crate) fn first(ctx: &QueryCtx, n: u64) -> Result<u64, Error> {
    Ok(FIRST.get(ctx, &n)?.unwrap_or(n))
}

pub(crate) fn current(ctx: &QueryCtx, n: u64) -> Result<u64, Error> {
    let first = first(ctx, n)?;
    Ok(LATEST.get(ctx, &first)?.unwrap_or(n))
}

pub(crate) fn earlier(ctx: &ExecCtx, approval: &Request) -> Result<(), Error> {
    let Subject::Decision(decision) = &approval.target else {
        return Ok(());
    };
    if let Some(n) = decision.instead_of.filter(|_| FIRST.has(ctx, &approval.n)) {
        again_next_block(ctx, &Op::TellEarlier { n })?;
    }
    Ok(())
}

pub(crate) fn tell_earlier(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let old = found(ctx, n)?;
    let last = found(ctx, current(ctx, n)?)?;
    crate::announced::ended_at(ctx, n, &last);
    earlier(ctx, &old)
}

fn original(ctx: &QueryCtx, n: u64) -> Result<Request, Error> {
    let asked = found(ctx, n)?;
    if !matches!(asked.target, Subject::Decision(_)) {
        return Err(invalid(format!(
            "request {n} is not a decision; read Request for what it asks"
        )));
    }
    if let Some(next) = AGAIN.get(ctx, &n)? {
        return Err(wrong_state(format!(
            "read decision {next} instead: it replaced {n}"
        )));
    }
    Ok(asked)
}

fn open(ctx: &QueryCtx, n: u64) -> Result<Request, Error> {
    let asked = original(ctx, n)?;
    if asked.state != State::Open {
        return Err(wrong_state(format!(
            "decision {n} is over; read Request for its answer"
        )));
    }
    Ok(asked)
}

pub(crate) fn answer(ctx: &ExecCtx, n: u64, answer: DecisionAnswer) -> Result<(), Error> {
    in_person(ctx)?;
    let asked = open(ctx, n)?;
    let by = ctx.sender_account()?;
    let Subject::Decision(d) = &asked.target else {
        return Err(invalid("answer a decision by its number"));
    };
    let given = match answer {
        DecisionAnswer::Points { mut yes } => {
            yes.sort_unstable();
            let invalid_yes = yes.last().is_some_and(|i| *i as usize >= d.points.len())
                || yes.windows(2).any(|pair| pair[0] == pair[1]);
            if invalid_yes {
                return Err(invalid(
                    "give each yes once, counting points from zero; leave no out",
                ));
            }
            Response::Decided { yes }
        }
        DecisionAnswer::Words { text } => {
            required("your answer in words", &text)?;
            Response::Wrote { text }
        }
        DecisionAnswer::Cleared => Response::Cleared,
    };
    record(ctx, asked, by, given)
}

fn record(ctx: &ExecCtx, mut asked: Request, by: u64, given: Response) -> Result<(), Error> {
    if !WAITING.has(ctx, &(by, asked.n)) {
        return Err(unauthorized(format!(
            "decision {} was not put to account {by}; read Request for who may answer",
            asked.n
        )));
    }
    rules::answer(ctx, &mut asked, by, given)
}

pub(crate) fn answered_at(ctx: &ExecCtx, n: u64, at: String) -> Result<(), Error> {
    in_person(ctx)?;
    let asked = open(ctx, n)?;
    if asked.asker != ctx.sender_account()? {
        return Err(unauthorized(format!(
            "only account {} who asked may record a reply; send them the message link",
            asked.asker
        )));
    }
    let by = talk::author(ctx, n, &at)?;
    record(ctx, asked, by, Response::Said { at })
}

pub(crate) fn words(d: &Decision) -> String {
    let mut lines = Vec::new();
    for p in &d.points {
        lines.extend(p.asks.clone());
        lines.push(format!("Today: {}", p.today));
        lines.push(format!("Yes ({}): {}", p.yes.says, p.yes.does));
        lines.push(format!("No ({}): {}", p.no.says, p.no.does));
        lines.extend(p.costs.as_ref().map(|cost| format!("Cost or risk: {cost}")));
        lines.push(match &p.undo {
            Undo::Can { how } => format!("To undo: {how}"),
            Undo::Cannot { why } => format!("Can't be undone: {why}"),
        });
        lines.push(format!(
            "I recommend {}: {}",
            p.side(p.recommends_yes).says,
            p.why
        ));
        lines.extend(p.pictures.iter().map(|picture| picture.alt.clone()));
    }
    lines.join("\n")
}
