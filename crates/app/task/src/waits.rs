//! What a waiting task waits on: links, each over by an activity that settles it whole or by its account's
//! act there, or messages of its own conversation, over by their account's next post anywhere in it. An
//! agent owner is told of each through harness Tell, and the last one over makes the task active.
use ::program::{AccountNumber, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted};
use subscriptions_contract::Announcement;

use crate::discussed::{is_agent, resource};
use crate::heard::{Reached, Settled};
use crate::rules::{set_status_at, step, stored};
use crate::state::{AWAITED, MORE_WAITS, TASKS, TELLING, TOLD_OF, WAITS};
use crate::{
    Happened, PageRequest, PageResponse, Stamp, Status, TaskId, TaskRow, Wait, WaitState, What,
};

/// Whom an activity wakes, the links of the waits it ends, and what the wholes among them came to.
pub(crate) enum Woken {
    Nothing,
    Ends(Vec<String>),
    Tells {
        agent: AccountNumber,
        ended: Vec<String>,
        wholes: Vec<String>,
    },
}

impl Woken {
    pub(crate) fn tells(&self) -> bool {
        matches!(self, Woken::Tells { .. })
    }
}

pub(crate) fn all(ctx: &QueryCtx, id: TaskId) -> Result<Vec<Wait>, Error> {
    let first = WAITS.get(ctx, &id)?;
    let more = MORE_WAITS.scan(ctx, MORE_WAITS.prefix_of(&id))?;
    let more = more.into_iter().map(|(_, wait)| wait);
    Ok(first.into_iter().chain(more).collect())
}

pub(crate) fn asks(wait: &Wait, account: AccountNumber) -> bool {
    wait.state == WaitState::Waiting && wait.awaited == Some(account)
}

fn keep(ctx: &ExecCtx, id: TaskId, mut waits: Vec<Wait>) -> Result<(), Error> {
    let before = all(ctx, id)?;
    for account in before.iter().filter_map(|wait| wait.awaited) {
        AWAITED.remove(ctx, &(account, id));
    }
    crate::recommended::forget_over(ctx, id, &before, &waits);
    for (place, _) in MORE_WAITS.scan(ctx, MORE_WAITS.prefix_of(&id))? {
        MORE_WAITS.remove(ctx, &place);
    }
    WAITS.remove(ctx, &id);
    waits.sort_by_key(|wait| wait.state == WaitState::Unwoken);
    for (place, wait) in waits.iter().enumerate() {
        match place {
            0 => WAITS.put(ctx, &id, wait),
            _ => MORE_WAITS.put(ctx, &(id, place as u64), wait),
        }
        let awaited = wait.awaited.filter(|_| wait.state != WaitState::Unwoken);
        if let Some(account) = awaited {
            AWAITED.insert(ctx, &(account, id));
        }
    }
    Ok(())
}

pub(crate) fn woken(
    ctx: &QueryCtx,
    task: &TaskRow,
    activity: &Announcement,
    reached: &Reached,
) -> Result<Woken, Error> {
    let mut ended = Vec::new();
    let mut wholes = Vec::new();
    for wait in all(ctx, task.id)? {
        let answered = wait.awaited.is_some() && wait.awaited == activity.by;
        let may_end = wait.state == WaitState::Waiting && (activity.settles || answered);
        let reaches = may_end && reached.is_at(ctx, task.id, &wait.link)?;
        if !reaches {
            continue;
        }
        let settled = match answered {
            true => Settled::ThereItself,
            false => reached.settled(ctx, activity, &wait.link)?,
        };
        match settled {
            Settled::InPart => continue,
            Settled::InWhole(whole) => wholes.push(whole),
            Settled::ThereItself => {}
        }
        ended.push(wait.link);
    }
    let owner_acted = task.owner.is_some() && task.owner == activity.by;
    let asked = activity.asks && !owner_acted;
    let told = asked || !ended.is_empty();
    let agent = match (told, task.owner) {
        (true, Some(owner)) => is_agent(ctx, owner)?.then_some(owner),
        _ => None,
    };
    Ok(match agent {
        Some(agent) => Woken::Tells {
            agent,
            ended,
            wholes,
        },
        None if ended.is_empty() => Woken::Nothing,
        None => Woken::Ends(ended),
    })
}

pub(crate) fn wake(
    ctx: &ExecCtx,
    task: &TaskRow,
    activity: &Announcement,
    address: &str,
    woken: Woken,
    at: Stamp,
) -> Result<(), Error> {
    let (agent, ended, wholes) = match woken {
        Woken::Nothing => return Ok(()),
        Woken::Ends(ended) => return end(ctx, task.id, &ended, at),
        Woken::Tells {
            agent,
            ended,
            wholes,
        } => (agent, ended, wholes),
    };
    mark(ctx, task.id, &ended, WaitState::Telling)?;
    let left: Vec<String> = (all(ctx, task.id)?.into_iter())
        .filter(|wait| wait.state == WaitState::Waiting)
        .map(|wait| wait.link)
        .collect();
    let whole: String = (wholes.iter()).map(|whole| format!(" ({whole})")).collect();
    let and = match (ended.is_empty(), left.is_empty()) {
        (true, _) => String::new(),
        (false, true) => format!(", which ended its wait{whole}{}", answers_to(task, agent)),
        (false, false) => format!(
            ", which ended its wait there{whole}; it still waits on {}",
            left.join(", ")
        ),
    };
    let text = format!(
        "task {} ({}): {} at {address}{and}",
        task.id, task.title, activity.text
    );
    let tell = harness_contract::Op::Tell {
        resource: resource(task.id),
        agent,
        by: at.by,
        text,
    };
    let sent = ctx.emit(harness_contract::PROGRAM, &tell, Wanted::Wanted);
    TELLING.put(ctx, &sent.seq, &(task.id, !ended.is_empty()));
    if !ended.is_empty() {
        TOLD_OF.put(ctx, &sent.seq, &ended);
    }
    Ok(())
}

fn answers_to(task: &TaskRow, agent: AccountNumber) -> String {
    let asked = task.requester.filter(|requester| *requester != agent);
    asked.map_or_else(String::new, |requester| {
        format!(
            ". Account {requester} asked for this task: once its work is over, post to them, where they asked, what came of it, and set it Done only after that post, since Done closes the conversation bound to the task and nothing it calls after that runs"
        )
    })
}

fn mark(ctx: &ExecCtx, id: TaskId, links: &[String], state: WaitState) -> Result<(), Error> {
    if links.is_empty() {
        return Ok(());
    }
    let mut waits = all(ctx, id)?;
    for wait in waits.iter_mut().filter(|wait| links.contains(&wait.link)) {
        wait.state = state;
    }
    keep(ctx, id, waits)
}

pub(crate) fn waits_so_already(
    ctx: &QueryCtx,
    id: TaskId,
    (link, awaited): (&str, Option<AccountNumber>),
    beside: bool,
) -> Result<bool, Error> {
    let waits = all(ctx, id)?;
    let so = |wait: &Wait| {
        let on_the_same = wait.link == link && wait.awaited == awaited;
        on_the_same && wait.state == WaitState::Waiting
    };
    let alone = waits.len() == 1;
    Ok(waits.iter().any(so) && (beside || alone))
}

pub(crate) fn waits_on(ctx: &ExecCtx, id: TaskId, wait: Wait, beside: bool) -> Result<(), Error> {
    let mut waits = match beside {
        true => all(ctx, id)?,
        false => Vec::new(),
    };
    waits.retain(|held| held.state != WaitState::Unwoken);
    match waits.iter_mut().find(|held| held.link == wait.link) {
        Some(held) => *held = wait,
        None => waits.push(wait),
    }
    keep(ctx, id, waits)
}

pub(crate) fn unmark(ctx: &ExecCtx, id: TaskId) -> Result<Vec<Wait>, Error> {
    let waits = all(ctx, id)?;
    keep(ctx, id, Vec::new())?;
    Ok(waits)
}

pub(crate) fn unmark_on(ctx: &ExecCtx, id: TaskId, links: &[String]) -> Result<Vec<Wait>, Error> {
    let on = |wait: &Wait| links.contains(&wait.link);
    let (over, left): (Vec<Wait>, Vec<Wait>) = all(ctx, id)?.into_iter().partition(on);
    if !over.is_empty() {
        keep(ctx, id, left)?;
    }
    Ok(over)
}

fn end(ctx: &ExecCtx, id: TaskId, links: &[String], at: Stamp) -> Result<(), Error> {
    let over = unmark_on(ctx, id, links)?;
    if over.is_empty() {
        return Ok(());
    }
    let mut task = stored(ctx, id)?;
    for wait in over {
        step(ctx, &mut task, at, What::Unawaited(wait.link));
    }
    crate::rules::put(ctx, &task)?;
    let waits_on = |wait: &Wait| wait.state != WaitState::Unwoken;
    let goes_on = task.status == Status::Waiting && !all(ctx, id)?.iter().any(waits_on);
    if goes_on {
        set_status_at(ctx, id, Status::Active, at)?;
    }
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((task, _)) = TELLING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    TELLING.remove(ctx, &id.seq);
    let ended = TOLD_OF.get(ctx, &id.seq)?.unwrap_or_default();
    TOLD_OF.remove(ctx, &id.seq);
    let mut row = stored(ctx, task)?;
    let at = Stamp {
        by: row.owner.unwrap_or(row.updated.by),
        height: ctx.env().height,
        time: ctx.env().time,
    };
    match outcome {
        Outcome::Applied { .. } => end(ctx, task, &ended, at),
        Outcome::Rejected(refused) => {
            mark(ctx, task, &ended, WaitState::Unwoken)?;
            let untold = Happened::Untold {
                refusal: refused.message.clone(),
            };
            let what = What::Happened {
                link: None,
                happened: untold,
            };
            step(ctx, &mut row, at, what);
            crate::rules::put(ctx, &row)
        }
    }
}

pub(crate) fn waits(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Wait)>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&tasks))?
        .slice(tasks)?;
    let mut waits = Vec::new();
    for id in asked.items {
        waits.extend(all(ctx, id)?.into_iter().map(|wait| (id, wait)));
    }
    Ok(PageResponse {
        height: asked.height,
        items: waits,
        next: asked.next,
    })
}

pub(crate) fn awaited_by(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    let listed = AWAITED.range_of(ctx, &account, page)?;
    let mut rows = Vec::new();
    for (_, id) in listed.items {
        rows.extend(TASKS.get(ctx, &id)?);
    }
    Ok(PageResponse {
        height: listed.height,
        items: rows,
        next: listed.next,
    })
}
