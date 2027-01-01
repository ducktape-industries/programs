//! An unanswered break task goes to the next taker. Only an assignment promises made starts a turn.
//! Tend reads the live task again: an old booking cannot assign work somebody else took over.
use ::program::within::ask_where_known;
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, Reply as Wanted};
use agents_trait::{ActivityState, Followed, Op, Query, Reply, Which};
use scheduler_role::{Op as Scheduler, When};
use tasks_trait::Task;

use crate::state::{ASKED, Asked};
use crate::{PageRequest, Promise, PromiseId, SECOND, telling, work};

const TIME_TO_ANSWER: u64 = 15 * 60 * SECOND;

pub(crate) fn leave(ctx: &ExecCtx, id: PromiseId) {
    ASKED.remove(ctx, &id);
}

fn book(ctx: &ExecCtx, id: PromiseId, asked: &Asked) {
    ASKED.put(ctx, &id, asked);
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let tend = crate::Op::Tend {
        promise: id,
        case: None,
    };
    let later = Scheduler::Book {
        when: When::Time(asked.due),
        target: env.program.clone(),
        payload: abi::encode(&tend),
        told: None,
    };
    ctx.emit(scheduler.clone(), &later, Wanted::Wanted);
}

pub(crate) fn carry(ctx: &ExecCtx, before: PromiseId, id: PromiseId) -> Result<(), Error> {
    if let Some(asked) = ASKED.get(ctx, &before)? {
        ASKED.put(ctx, &id, &asked);
    }
    Ok(())
}

pub(crate) fn again(ctx: &ExecCtx, id: PromiseId) -> Result<(), Error> {
    if let Some(mut asked) = ASKED.get(ctx, &id)? {
        asked.due = ctx.env().time.saturating_add(TIME_TO_ANSWER);
        book(ctx, id, &asked);
    }
    Ok(())
}

fn link(ctx: &QueryCtx, task: &Task) -> Option<String> {
    let path = ducklink::path(&task.kept_by, &[&task.id.to_string()])?;
    telling::link(ctx, &path)
}

fn newest(ctx: &QueryCtx, at: &messaging_trait::Address) -> Result<u64, Error> {
    let heads = messaging_trait::heads(ctx, vec![at.resource.clone()])?;
    Ok(heads.first().and_then(|head| head.newest).unwrap_or(0))
}

pub(crate) fn asked(
    ctx: &ExecCtx,
    promise: &Promise,
    task: &Task,
    owner: Option<AccountNumber>,
    passed: Vec<AccountNumber>,
) {
    let Some(holder) = owner else {
        return leave(ctx, promise.id);
    };
    let through = link(ctx, task)
        .and_then(|link| messaging_trait::named(ctx, &link).ok().flatten())
        .and_then(|(at, _)| newest(ctx, &at).ok())
        .unwrap_or(0);
    let ask = Asked {
        task: task.id,
        holder,
        due: ctx.env().time.saturating_add(TIME_TO_ANSWER),
        through,
        passed,
    };
    book(ctx, promise.id, &ask);
}

fn working(ctx: &QueryCtx, link: String, holder: AccountNumber) -> Result<bool, Error> {
    let at = Query::At {
        which: Which::Link(link),
        page: PageRequest::every(),
    };
    let Some(Reply::At(work)) = ask_where_known::<Op>(ctx, &at)? else {
        return Ok(false);
    };
    if work.next.is_some() {
        return Ok(true);
    }
    let mut of = Vec::new();
    for row in work.items {
        let Some(one) = row.read() else {
            return Ok(true);
        };
        if one.agent != holder {
            continue;
        }
        if one.waits_on.is_some() {
            return Ok(true);
        }
        if one.is_at_work {
            of.push(Followed::by_its_turn(one.conversation));
        }
    }
    if of.is_empty() {
        return Ok(false);
    }
    let expected = of.len();
    let Some(Reply::Now(now)) = ask_where_known::<Op>(ctx, &Query::Now { of })? else {
        return Ok(true);
    };
    if now.len() != expected {
        return Ok(true);
    }
    Ok(now.iter().any(|row| {
        let Some(one) = row.read() else { return true };
        let moving = matches!(
            one.does,
            Some(
                ActivityState::Preparing
                    | ActivityState::Answering
                    | ActivityState::Tools
                    | ActivityState::Waiting
            )
        );
        moving && one.unanswered.is_none()
    }))
}

enum Answer {
    Taken,
    LookAgain,
    Silent,
}

fn answer(ctx: &QueryCtx, task: &Task, asked: &mut Asked) -> Result<Answer, Error> {
    let Some(link) = link(ctx, task) else {
        return Ok(Answer::LookAgain);
    };
    if let Some((at, _)) = messaging_trait::named(ctx, &link)? {
        let last = newest(ctx, &at)?;
        if last > asked.through {
            let first = Some(asked.through + 1);
            let said =
                messaging_trait::messages(ctx, at, first, None, PageRequest::first(store::LISTED))?;
            for word in said.items {
                if word.seq <= asked.through {
                    continue;
                }
                asked.through = word.seq;
                let reply = !word.deleted
                    && word.notice().is_none()
                    && word.author == Principal::Account(asked.holder);
                if reply {
                    return Ok(Answer::Taken);
                }
            }
            if asked.through < last {
                return Ok(Answer::LookAgain);
            }
        }
    }
    match working(ctx, link, asked.holder)? {
        true => Ok(Answer::LookAgain),
        false => Ok(Answer::Silent),
    }
}

pub(crate) fn outstanding(
    ctx: &ExecCtx,
    id: PromiseId,
    task: &Task,
    holder: Option<AccountNumber>,
) -> Result<Option<Asked>, Error> {
    let Some(asked) = ASKED.get(ctx, &id)? else {
        return Ok(None);
    };
    let same = asked.task == task.id && Some(asked.holder) == holder;
    if same {
        return Ok(Some(asked));
    }
    leave(ctx, id);
    Ok(None)
}

pub(crate) fn passes(
    ctx: &ExecCtx,
    promise: &Promise,
    task: &Task,
    mut ask: Asked,
) -> Result<Option<(AccountNumber, Vec<AccountNumber>)>, Error> {
    if ask.due > ctx.env().time {
        return Ok(None);
    }
    let Some(next) = work::next_active(ctx, promise, &ask)? else {
        return Ok(None);
    };
    match answer(ctx, task, &mut ask).unwrap_or(Answer::LookAgain) {
        Answer::Taken => leave(ctx, promise.id),
        Answer::LookAgain => {
            ask.due = ctx.env().time.saturating_add(TIME_TO_ANSWER);
            book(ctx, promise.id, &ask);
        }
        Answer::Silent => {
            if !ask.passed.contains(&ask.holder) {
                ask.passed.push(ask.holder);
            }
            return Ok(Some((next, ask.passed)));
        }
    }
    Ok(None)
}
