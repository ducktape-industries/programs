//! A waiting task's one wait: the link it waits on and the account whose own act there ends it.
//! An activity settling that link, or that account's act there, ends it; an agent owner is told
//! through harness Tell, and the task is active again once harness takes it (`replied`).
use ::program::{AccountNumber, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted};
use subscriptions_contract::Announcement;

use crate::discussed::{is_agent, resource};
use crate::rules::{set_status_at, step, stored};
use crate::state::{AWAITED, TASKS, TELLING, WAITS};
use crate::{
    Happened, PageRequest, PageResponse, Stamp, Status, TaskId, TaskRow, Wait, WaitState, What,
};

pub(crate) enum Woken {
    Nothing,
    Ends,
    Tells { agent: AccountNumber, waited: bool },
}

impl Woken {
    pub(crate) fn tells(&self) -> bool {
        matches!(self, Woken::Tells { .. })
    }
}

pub(crate) fn woken(
    ctx: &QueryCtx,
    task: &TaskRow,
    activity: &Announcement,
    direct: &[String],
) -> Result<Woken, Error> {
    let wait = WAITS.get(ctx, &task.id)?;
    let on_the_wait = wait
        .as_ref()
        .is_some_and(|wait| direct.contains(&wait.link));
    let waiting = wait
        .as_ref()
        .is_some_and(|wait| wait.state == WaitState::Waiting);
    let awaited = wait.and_then(|wait| wait.awaited);
    let ends = on_the_wait && waiting;
    let settled = ends && activity.settles;
    let answered = ends && awaited.is_some() && awaited == activity.by;
    let owner_acted = task.owner.is_some() && task.owner == activity.by;
    let asked = activity.asks && !owner_acted;
    let needs_the_owner = settled || asked;
    let agent = match (needs_the_owner, task.owner) {
        (true, Some(owner)) => is_agent(ctx, owner)?.then_some(owner),
        _ => None,
    };
    Ok(match (settled, answered, agent) {
        (true, _, Some(agent)) => Woken::Tells {
            agent,
            waited: true,
        },
        (true, _, None) | (false, true, _) => Woken::Ends,
        (false, false, Some(agent)) if asked => Woken::Tells {
            agent,
            waited: false,
        },
        _ => Woken::Nothing,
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
    match woken {
        Woken::Nothing => Ok(()),
        Woken::Ends => end(ctx, task.id, at),
        Woken::Tells { agent, waited } => {
            let text = format!(
                "task {} ({}): {} at {address}",
                task.id, task.title, activity.text
            );
            let tell = harness_contract::Op::Tell {
                resource: resource(task.id),
                agent,
                by: at.by,
                text,
            };
            let sent = ctx.emit(harness_contract::PROGRAM, &tell, Wanted::Wanted);
            TELLING.put(ctx, &sent.seq, &(task.id, waited));
            if waited {
                mark(ctx, task.id, WaitState::Telling)?;
            }
            Ok(())
        }
    }
}

fn mark(ctx: &ExecCtx, id: TaskId, state: WaitState) -> Result<(), Error> {
    let Some(mut wait) = WAITS.get(ctx, &id)? else {
        return Ok(());
    };
    wait.state = state;
    WAITS.put(ctx, &id, &wait);
    if let (WaitState::Unwoken, Some(account)) = (state, wait.awaited) {
        AWAITED.remove(ctx, &(account, id));
    }
    Ok(())
}

pub(crate) fn words(link: &str) -> String {
    let Ok(named) = ducklink::Link::parse(link) else {
        return link.to_owned();
    };
    let program = named.program.rsplit('/').next().unwrap_or_default();
    format!("{program} {}", named.tail.join("/"))
}

pub(crate) fn waits_on(ctx: &ExecCtx, id: TaskId, wait: &Wait) {
    WAITS.put(ctx, &id, wait);
    if let Some(account) = wait.awaited {
        AWAITED.insert(ctx, &(account, id));
    }
}

pub(crate) fn unmark(ctx: &ExecCtx, id: TaskId) -> Result<Option<Wait>, Error> {
    let Some(wait) = WAITS.get(ctx, &id)? else {
        return Ok(None);
    };
    WAITS.remove(ctx, &id);
    if let Some(account) = wait.awaited {
        AWAITED.remove(ctx, &(account, id));
    }
    Ok(Some(wait))
}

fn end(ctx: &ExecCtx, id: TaskId, at: Stamp) -> Result<(), Error> {
    let Some(wait) = unmark(ctx, id)? else {
        return Ok(());
    };
    let mut task = stored(ctx, id)?;
    step(ctx, &mut task, at, What::Unawaited(wait.link));
    TASKS.put(ctx, &id, &task);
    if task.status == Status::Waiting {
        set_status_at(ctx, id, Status::Active, at)?;
    }
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((task, waited)) = TELLING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    TELLING.remove(ctx, &id.seq);
    let mut row = stored(ctx, task)?;
    let at = Stamp {
        by: row.owner.unwrap_or(row.updated.by),
        height: ctx.env().height,
        time: ctx.env().time,
    };
    match outcome {
        Outcome::Applied { .. } if waited => end(ctx, task, at),
        Outcome::Applied { .. } => Ok(()),
        Outcome::Rejected(refused) => {
            if waited {
                mark(ctx, task, WaitState::Unwoken)?;
            }
            let untold = Happened::Untold {
                refusal: refused.message.clone(),
            };
            let what = What::Happened {
                link: None,
                happened: untold,
            };
            step(ctx, &mut row, at, what);
            TASKS.put(ctx, &task, &row);
            Ok(())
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
        waits.extend(WAITS.get(ctx, &id)?.map(|wait| (id, wait)));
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
