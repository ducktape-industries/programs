//! What a waiting task waits on: links, each over by an activity that settles it whole or by its account's
//! act there, or messages of its own conversation, over by their account's next post anywhere in it. One
//! asks its account something, or only holds the task until they speak; a question is over too once it is
//! cleared off their list, and is not asked there again. An agent owner is told of each through harness
//! Tell, and the last one over makes the task active.
use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted, stale,
    wrong_state,
};
use abi::open::Open;
use subscriptions_contract::Announcement;

use crate::discussed::{is_agent, resource};
use crate::heard::{Reached, Settled};
use crate::rules::{address, kept, set_status_at, stamp, step, stored};
use crate::state::{AWAITED, CLEARED, MORE_WAITS, TASKS, TELLING, TOLD_OF, WAITS, WaitRow};
use crate::{
    Dealt, Happened, Held, PageRequest, PageResponse, Stamp, Status, TaskId, TaskRow, Wait,
    WaitState, What,
};

/// How a wait joins those a task has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Joins {
    InPlaceOfAll,
    Beside,
    /// Beside them, and asking its account nothing.
    Holding,
}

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

pub(crate) fn all(ctx: &QueryCtx, id: TaskId) -> Result<Vec<WaitRow>, Error> {
    let first = WAITS.get(ctx, &id)?;
    let more = MORE_WAITS.scan(ctx, MORE_WAITS.prefix_of(&id))?;
    let more = more.into_iter().map(|(_, wait)| wait);
    Ok(first.into_iter().chain(more).collect())
}

fn keep(ctx: &ExecCtx, id: TaskId, mut waits: Vec<WaitRow>) -> Result<(), Error> {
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
        if let Some(account) = wait.asks() {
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
    tell(ctx, task.id, (agent, at.by), text, ended);
    Ok(())
}

/// Has harness tell a task's agent owner what `by` did; the waits at `ended` are over once it takes that.
fn tell(
    ctx: &ExecCtx,
    id: TaskId,
    (agent, by): (AccountNumber, AccountNumber),
    text: String,
    ended: Vec<String>,
) {
    let tell = harness_contract::Op::Tell {
        resource: resource(id),
        agent,
        by,
        text,
    };
    let sent = ctx.emit(harness_contract::PROGRAM, &tell, Wanted::Wanted);
    TELLING.put(ctx, &sent.seq, &(id, !ended.is_empty()));
    if !ended.is_empty() {
        TOLD_OF.put(ctx, &sent.seq, &ended);
    }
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
    joins: Joins,
) -> Result<bool, Error> {
    let waits = all(ctx, id)?;
    let holds = joins == Joins::Holding;
    let so = |wait: &WaitRow| {
        let on_the_same = wait.link == link && wait.awaited == awaited;
        on_the_same && wait.holds.0 == holds && wait.state == WaitState::Waiting
    };
    let has_its_place = joins != Joins::InPlaceOfAll || waits.len() == 1;
    Ok(waits.iter().any(so) && has_its_place)
}

pub(crate) fn waits_on(
    ctx: &ExecCtx,
    id: TaskId,
    wait: WaitRow,
    joins: Joins,
) -> Result<(), Error> {
    let mut waits = match joins {
        Joins::InPlaceOfAll => Vec::new(),
        Joins::Beside | Joins::Holding => all(ctx, id)?,
    };
    waits.retain(|held| held.state != WaitState::Unwoken);
    match waits.iter_mut().find(|held| held.link == wait.link) {
        Some(held) => *held = wait,
        None => waits.push(wait),
    }
    keep(ctx, id, waits)
}

/// Refuses to ask an account anew what it cleared off its list.
pub(crate) fn may_ask(
    ctx: &QueryCtx,
    id: TaskId,
    link: &str,
    account: AccountNumber,
) -> Result<(), Error> {
    match CLEARED.has(ctx, &(id, link.to_owned(), account)) {
        false => Ok(()),
        true => Err(wrong_state(format!(
            "account {account} cleared what task {id} asked at {link}, so it is not asked there again. Go on with what can be undone. Only a new question may go on their list: post it as a message of its own and await them there. To keep still until they speak, hold at {link} until {account}"
        ))),
    }
}

/// What whoever awaits a person is answered: that they ask them something, and what to send where they do not.
pub(crate) fn asked_of(
    ctx: &QueryCtx,
    id: TaskId,
    account: AccountNumber,
) -> Result<Option<String>, Error> {
    let says = format!(
        "task {id} now stands on account {account}'s list of what waits on them, as a question to answer. If they only told you to hold on, or you ask them nothing, send hold with the same task and link and until {account}: it takes this wait's place and stands on no list"
    );
    Ok((!is_agent(ctx, account)?).then_some(says))
}

const CLEARED_TELLS: &str = "was cleared off their list, unanswered. That is no yes: go on with what can be undone, by your own judgment, and leave undone what nobody can take back, costs money or sends words out. Do not ask it again: await refuses them at that link. If nothing can go on without them, hold there until they speak";

/// Takes the question a task asks an account at a link off that account's list, for good.
pub(crate) fn clear(
    ctx: &ExecCtx,
    id: TaskId,
    to: String,
    account: AccountNumber,
    asked: u64,
) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let link = address(ctx, to)?;
    let cleared = (id, link.clone(), account);
    let asks = |wait: &WaitRow| wait.link == link && wait.asks() == Some(account);
    let Some(wait) = all(ctx, id)?.into_iter().find(asks) else {
        return match CLEARED.has(ctx, &cleared) {
            true => Ok(()),
            false => Err(wrong_state(format!(
                "task {id} asks account {account} nothing at {link}: Waits answers what it waits on"
            ))),
        };
    };
    if wait.at.height != asked {
        return Err(stale(format!(
            "task {id} asked account {account} anew at {link} at height {}, and you read what it asked at {asked}: read it again first",
            wait.at.height
        )));
    }
    let at = stamp(ctx)?;
    CLEARED.insert(ctx, &cleared);
    let address = crate::heard::own_address(ctx, id).unwrap_or_default();
    let what = What::Happened {
        link: Some(link.clone()),
        happened: Dealt::Cleared(account).happened(address),
    };
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    let ended = vec![link.clone()];
    let other = task.owner.filter(|owner| *owner != at.by);
    let told = match other {
        Some(owner) => is_agent(ctx, owner)?.then_some(owner),
        None => None,
    };
    let Some(agent) = told else {
        return end(ctx, id, &ended, at);
    };
    mark(ctx, id, &ended, WaitState::Telling)?;
    let text = format!(
        "task {id} ({}): what it asks account {account} at {link} {CLEARED_TELLS}",
        task.title
    );
    tell(ctx, id, (agent, at.by), text, ended);
    Ok(())
}

pub(crate) fn unmark(ctx: &ExecCtx, id: TaskId) -> Result<Vec<WaitRow>, Error> {
    let waits = all(ctx, id)?;
    keep(ctx, id, Vec::new())?;
    Ok(waits)
}

pub(crate) fn unmark_on(
    ctx: &ExecCtx,
    id: TaskId,
    links: &[String],
) -> Result<Vec<WaitRow>, Error> {
    let on = |wait: &WaitRow| links.contains(&wait.link);
    let (over, left): (Vec<WaitRow>, Vec<WaitRow>) = all(ctx, id)?.into_iter().partition(on);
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
    let waits_on = |wait: &WaitRow| wait.state != WaitState::Unwoken;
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
        let every = all(ctx, id)?.into_iter();
        waits.extend(every.map(|wait| (id, wait.answered())));
    }
    Ok(PageResponse {
        height: asked.height,
        items: waits,
        next: asked.next,
    })
}

pub(crate) fn holds(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Open<Held>)>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&tasks))?
        .slice(tasks)?;
    let mut held = Vec::new();
    for id in asked.items {
        let holds = |wait: &WaitRow| wait.holds.0 && wait.state == WaitState::Waiting;
        for wait in all(ctx, id)?.into_iter().filter(holds) {
            let WaitRow {
                link, awaited, at, ..
            } = wait;
            held.extend(awaited.map(|until| (id, Open::from(Held { link, until, at }))));
        }
    }
    Ok(PageResponse {
        height: asked.height,
        items: held,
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
