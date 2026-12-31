//! What a waiting task waits on and what ends each: an end at its link, its account's act there, their next post in the
//! task's own conversation where a message asks them something, or the question cleared off their list, never to be asked
//! there again. An agent owner is told of each by a notice, and the last one over makes the task active. A task has one
//! question open for a person at a time: one more takes the place of the first and covers it.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, stale, wrong_state};
use abi::open::Open;
use identity_role::Standing;
use subscriber_trait::Announcement;

use crate::discussed::{agent, is_agent};
use crate::heard::{Reached, Settled};
use crate::rules::{address, kept, set_status_at, stamp, step, stored};
use crate::state::{AWAITED, CLEARED, MESSAGES_LINKED, MORE_WAITS, TASKS, WAITS, WaitRow};
use crate::{
    Dealt, Happened, Held, PageRequest, PageResponse, Stamp, Status, TaskId, TaskRow, Wait,
    WaitState, What,
};

/// How a wait joins those a task has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Joins {
    InPlaceOfAll,
    /// Beside the others, in the place of those at these links.
    InPlaceOf(Vec<String>),
    Beside,
    /// Beside them, and asking its account nothing.
    Holding,
}

impl Joins {
    fn takes_the_place_of(&self, link: &str) -> bool {
        match self {
            Joins::InPlaceOf(links) => links.iter().any(|over| over == link),
            Joins::InPlaceOfAll | Joins::Beside | Joins::Holding => false,
        }
    }
}

/// Whom an activity wakes, the links of the waits it ends, and what is said of those: what a whole came
/// to, and where a question answered in the task was asked.
pub(crate) enum Woken {
    Nothing,
    Ends(Vec<String>),
    Tells {
        agent: AccountNumber,
        standing: Standing,
        ended: Vec<String>,
        said_of_them: Vec<String>,
    },
}

pub(crate) fn all(ctx: &QueryCtx, id: TaskId) -> Result<Vec<WaitRow>, Error> {
    let first = WAITS.get(ctx, &id)?;
    let more = MORE_WAITS.scan(ctx, MORE_WAITS.prefix_of(&id))?;
    let more = more.into_iter().map(|(_, wait)| wait);
    Ok(first.into_iter().chain(more).collect())
}

/// All a task waits on an account for, its own act somewhere among them.
pub(crate) fn asking(
    ctx: &QueryCtx,
    id: TaskId,
    account: AccountNumber,
) -> Result<Vec<WaitRow>, Error> {
    let mut waits = all(ctx, id)?;
    waits.retain(|wait| wait.asks() == Some(account));
    Ok(waits)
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

fn is_answered_in_the_task(
    ctx: &QueryCtx,
    id: TaskId,
    wait: &WaitRow,
    (activity, reached): (&Announcement, &Reached),
) -> bool {
    let is_said_here_by_whom_it_asks =
        reached.in_its_own_talk && wait.asks().is_some() && wait.asks() == activity.by;
    is_said_here_by_whom_it_asks && MESSAGES_LINKED.has(ctx, &(id, wait.link.clone()))
}

pub(crate) fn woken(
    ctx: &QueryCtx,
    task: &TaskRow,
    activity: &Announcement,
    reached: &Reached,
) -> Result<Woken, Error> {
    let mut ended = Vec::new();
    let mut said_of_them = Vec::new();
    for wait in all(ctx, task.id)? {
        if is_answered_in_the_task(ctx, task.id, &wait, (activity, reached)) {
            said_of_them.push(format!("the question at {}", wait.link));
            ended.push(wait.link);
            continue;
        }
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
            Settled::InWhole(whole) => said_of_them.push(whole),
            Settled::ThereItself => {}
        }
        ended.push(wait.link);
    }
    let owner_acted = task.owner.is_some() && task.owner == activity.by;
    let asked = activity.asks && !owner_acted;
    let told = asked || !ended.is_empty();
    let agent = match (told, task.owner) {
        (true, Some(owner)) => agent(ctx, owner)?.map(|standing| (owner, standing)),
        _ => None,
    };
    Ok(match agent {
        Some((agent, standing)) => Woken::Tells {
            agent,
            standing,
            ended,
            said_of_them,
        },
        None if ended.is_empty() => Woken::Nothing,
        None => Woken::Ends(ended),
    })
}

/// What an owner that is an agent at work reads of an activity it is to act on.
pub(crate) fn told(
    ctx: &QueryCtx,
    task: &TaskRow,
    activity: &Announcement,
    address: &str,
    woken: &Woken,
) -> Result<Option<(AccountNumber, String)>, Error> {
    let (agent, ended, said_of_them) = match woken {
        Woken::Tells {
            agent,
            standing: Standing::Active,
            ended,
            said_of_them,
        } => (*agent, ended, said_of_them),
        Woken::Tells { .. } | Woken::Nothing | Woken::Ends(_) => return Ok(None),
    };
    let goes_on = |wait: &WaitRow| wait.state == WaitState::Waiting && !ended.contains(&wait.link);
    let left: Vec<String> = (all(ctx, task.id)?.into_iter())
        .filter(goes_on)
        .map(|wait| wait.link)
        .collect();
    let which: String = (said_of_them.iter())
        .map(|said| format!(" ({said})"))
        .collect();
    let and = match (ended.is_empty(), left.is_empty()) {
        (true, _) => String::new(),
        (false, true) => {
            let answers_to = answers_to(task, agent);
            format!(", which ended its wait{which}{answers_to}")
        }
        (false, false) => format!(
            ", which ended its wait there{which}; it still waits on {}",
            left.join(", ")
        ),
    };
    let words = format!("{} at {address}{and}", activity.text);
    Ok(Some((agent, words)))
}

fn answers_to(task: &TaskRow, agent: AccountNumber) -> String {
    let asked = task.requester.filter(|requester| *requester != agent);
    asked.map_or_else(String::new, |requester| {
        format!(
            ". Account {requester} asked for this task: once its work is over, post to them, where they asked, what came of it, and set it Done only after that post, since Done closes the conversation opened for the task and nothing it calls after that runs"
        )
    })
}

/// Ends the waits an activity ended. One whose owner is an agent that is not at work stays, told to
/// nobody, for a person to see.
pub(crate) fn over(ctx: &ExecCtx, task: &TaskRow, woken: Woken, at: Stamp) -> Result<(), Error> {
    let (owner, standing, ended) = match woken {
        Woken::Nothing => return Ok(()),
        Woken::Ends(ended) => return end(ctx, task.id, &ended, at),
        Woken::Tells {
            agent,
            standing,
            ended,
            ..
        } => (agent, standing, ended),
    };
    let at = Stamp { by: owner, ..at };
    if standing == Standing::Active {
        return end(ctx, task.id, &ended, at);
    }
    mark(ctx, task.id, &ended, WaitState::Unwoken)?;
    let untold = Happened::Untold {
        refusal: format!("account {owner} is no agent at work: it is {standing:?}"),
    };
    let what = What::Happened {
        link: None,
        happened: untold,
    };
    let mut row = stored(ctx, task.id)?;
    step(ctx, &mut row, at, what);
    crate::rules::put(ctx, &row)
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
    joins: &Joins,
) -> Result<bool, Error> {
    let waits = all(ctx, id)?;
    let holds = *joins == Joins::Holding;
    let so = |wait: &WaitRow| {
        let on_the_same = wait.link == link && wait.awaited == awaited;
        on_the_same && wait.holds.0 == holds && wait.state == WaitState::Waiting
    };
    let has_its_place = *joins != Joins::InPlaceOfAll || waits.len() == 1;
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
        Joins::InPlaceOf(_) | Joins::Beside | Joins::Holding => all(ctx, id)?,
    };
    waits.retain(|held| held.state != WaitState::Unwoken);
    waits.retain(|held| !joins.takes_the_place_of(&held.link));
    match waits.iter_mut().find(|held| held.link == wait.link) {
        Some(held) => *held = wait,
        None => waits.push(wait),
    }
    keep(ctx, id, waits)
}

/// What waits on the account for words, as opposed to a review, a signature or another act. Their next post in the
/// task answers just these: a wait in the task itself or one on a message the task linked.
fn questions(
    ctx: &QueryCtx,
    id: TaskId,
    account: AccountNumber,
    waits: &[WaitRow],
) -> Result<Vec<String>, Error> {
    let mut open = Vec::new();
    for wait in waits.iter().filter(|wait| wait.asks() == Some(account)) {
        let in_a_message = MESSAGES_LINKED.has(ctx, &(id, wait.link.clone()));
        if in_a_message || crate::heard::is_its_own_talk(ctx, id, &wait.link)? {
            open.push(wait.link.clone());
        }
    }
    Ok(open)
}

/// A replacement names the open questions it covers and a fresh message, never a link whose wait it would displace.
/// A person reads one question per task; an agent answers each message that tags it.
pub(crate) fn asks_one_thing(
    ctx: &QueryCtx,
    id: TaskId,
    (link, account): (&str, AccountNumber),
    joins: &Joins,
) -> Result<(), Error> {
    let replacing = matches!(joins, Joins::InPlaceOf(_));
    if !replacing && is_agent(ctx, account)? {
        return Ok(());
    }
    let message = crate::said::asked_in(ctx, id, link).is_some();
    if !replacing && !message && !crate::heard::is_its_own_talk(ctx, id, link)? {
        return Ok(());
    }
    let waits = all(ctx, id)?;
    let open = questions(ctx, id, account, &waits)?;
    if let Joins::InPlaceOf(links) = joins {
        are_open(id, account, &open, links)?;
        if !message || waits.iter().any(|wait| wait.link == link) {
            return Err(invalid(format!(
                "task {id} needs a new message for the combined question, not {link}: post it in the task or a room and give that message's link, one the task does not wait on already"
            )));
        }
    }
    if open
        .iter()
        .all(|asked| asked == link || joins.takes_the_place_of(asked))
    {
        return Ok(());
    }
    let there = open.join(" and ");
    Err(wrong_state(format!(
        "task {id} has a question open for account {account} already, at {there}, and it asks a person one thing at a time: of two they answer one and never see that the other is open. Read that one again and post one message that puts both as a single decision, thought through anew and not one pasted under the other, its first line the question itself. Then send await_instead with that message as link, awaited {account} and in instead_of {open:?}: it takes the place of what is open in the same act, and every other wait stays. After it recommend the answer, with a part for each thing they may take or leave"
    )))
}

/// Refuses to put a question in the place of any the task has not open for that account.
fn are_open(
    id: TaskId,
    account: AccountNumber,
    open: &[String],
    links: &[String],
) -> Result<(), Error> {
    if links.is_empty() {
        return Err(invalid(
            "instead_of names no question: give the link of each one this takes the place of, as Waits answers them, or send await_also where the task asks that account nothing yet",
        ));
    }
    match links.iter().find(|link| !open.contains(link)) {
        None => Ok(()),
        Some(over) => Err(stale(format!(
            "task {id} has no question open for account {account} at {over}: they answered or cleared it since you read it, or it never asked them there. Read what they said and ask only what is left"
        ))),
    }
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
    let told = match task.owner.filter(|owner| *owner != at.by) {
        Some(owner) => agent(ctx, owner)?.map(|standing| (owner, standing)),
        None => None,
    };
    let Some((agent, standing)) = told else {
        return end(ctx, id, &ended, at);
    };
    if standing == Standing::Active {
        let words = format!("what it asks account {account} at {link} {CLEARED_TELLS}");
        crate::discussed::notify(ctx, &task, at, &what, Some((agent, words)))?;
    }
    let woken = Woken::Tells {
        agent,
        standing,
        ended,
        said_of_them: Vec::new(),
    };
    over(ctx, &task, woken, at)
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
