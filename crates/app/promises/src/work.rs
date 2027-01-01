//! The work on a promise: the task its breaking opened, which stays open until it is back, or, where
//! its cases are work themselves, the task of each. Tend brings either in line with how things
//! stand, whoever sends it and however often: opened where there is none, handed on where its holder
//! stops or leaves a break unanswered, done where nobody holds what is over.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx, invalid, not_found};
use identity_role::{Kind, Reference, Standing, ask};
use scheduler_role::run_apart;
use tasks_trait::{Over, Stands as TaskStands, Task};

use crate::state::{BREAKS, CASES, PROMISES, Path, TASK_AT, WORK_AT, Work, case, promise};
use crate::{
    Break, BreakOf, Came, Case, Measure, Op, Promise, PromiseId, Stands, TaskId, Which, answer,
    counting, hearing, telling,
};

const EARLIER_TASKS: usize = 5;
const KEPT_EVERY_TASK_BEFORE_THE_TRAIT: &str = "ducktape-industries/task";

pub(crate) fn tend_apart(ctx: &ExecCtx, promise: PromiseId, case: Work) {
    let tend = Op::Tend { promise, case };
    run_apart(ctx, ctx.env().program.clone(), abi::encode(&tend));
}

fn standings(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<Option<Standing>>, Error> {
    let are = accounts.iter().copied().map(Reference::Account).collect();
    let known = ctx.ask_role(ask::Who { are })?.into_iter();
    let standing = known.map(|known| Some(known?.read()?.standing));
    Ok(standing.collect())
}

/// Refuses an account that never will act: one there is not, or one revoked.
pub(crate) fn may_act(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<(), Error> {
    for (account, standing) in accounts.iter().zip(standings(ctx, accounts)?) {
        match standing {
            Some(Standing::Active | Standing::Suspended) => {}
            Some(Standing::Revoked) => {
                return Err(invalid(format!(
                    "account {account} is revoked, so it takes nothing up"
                )));
            }
            None => return Err(not_found(format!("there is no account {account}"))),
        }
    }
    Ok(())
}

/// Who takes up what nobody holds: the first taker who acts, else the first who is only suspended.
fn who_takes_it(ctx: &QueryCtx, takers: &[AccountNumber]) -> Result<Option<AccountNumber>, Error> {
    let standings = standings(ctx, takers)?;
    let first = |wanted: Standing| {
        let mut stand = takers.iter().zip(&standings);
        let found = stand.find(|(_, standing)| **standing == Some(wanted));
        found.map(|(taker, _)| *taker)
    };
    Ok(first(Standing::Active).or_else(|| first(Standing::Suspended)))
}

pub(crate) fn next_active(
    ctx: &QueryCtx,
    promise: &Promise,
    asked: &crate::state::Asked,
) -> Result<Option<AccountNumber>, Error> {
    let left: Vec<_> = promise
        .terms
        .takers
        .iter()
        .copied()
        .filter(|t| *t != asked.holder && !asked.passed.contains(t))
        .collect();
    let states = standings(ctx, &left)?;
    let mut choices = left.into_iter().zip(states);
    Ok(choices.find_map(|(t, state)| (state == Some(Standing::Active)).then_some(t)))
}

fn task_where_it_was_opened(
    ctx: &QueryCtx,
    promise: PromiseId,
    work: &Work,
    task: Option<TaskId>,
) -> Result<Option<Task>, Error> {
    let places = WORK_AT.get(ctx, &(promise, work.clone()))?;
    let at = places.and_then(|places| places.into_iter().next());
    let (Some(id), Some(at)) = (task, at) else {
        return Ok(None);
    };
    let kept_by = hearing::program_at(&hearing::now(ctx, &at)?)?;
    let is_kept = ctx.code_of(&kept_by)?.is_some();
    Ok(is_kept.then_some(Task { kept_by, id }))
}

fn manager_of(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    let profile = ctx.ask_role(ask::Profile { number })?;
    Ok(profile.and_then(|profile| match profile.kind {
        Kind::Program { manager, .. } => Some(manager),
        _ => None,
    }))
}

fn address(ctx: &QueryCtx, program: &str, id: u64) -> Result<Path, Error> {
    let address = ducklink::path(program, &[&id.to_string()]).unwrap_or_default();
    hearing::kept(ctx, &address)
}

pub(crate) fn task_at(ctx: &QueryCtx, of: BreakOf) -> Result<Option<String>, Error> {
    let of = (of.promise, of.n);
    let Some(task) = BREAKS.get(ctx, &of)?.and_then(|broke| broke.task) else {
        return Ok(None);
    };
    let at = match TASK_AT.get(ctx, &of)? {
        Some(at) => at,
        None => address(ctx, KEPT_EVERY_TASK_BEFORE_THE_TRAIT, task.into())?,
    };
    hearing::now(ctx, &at).map(Some)
}

pub(crate) fn earlier_tasks(
    ctx: &QueryCtx,
    promise: PromiseId,
    n: u64,
) -> Result<Vec<(u64, String)>, Error> {
    let at = |n| task_at(ctx, BreakOf { promise, n });
    let mut earlier = Vec::new();
    let mut previous = n - 1;
    for _ in 0..store::LISTED {
        let enough = previous == 0 || earlier.len() == EARLIER_TASKS;
        if enough {
            break;
        }
        let Some(task) = at(previous)? else {
            previous -= 1;
            continue;
        };
        if !earlier.iter().any(|(_, seen)| seen == &task) {
            earlier.push((previous, task));
            previous -= 1;
            continue;
        }
        let mut before = 0_u64;
        let mut same = previous;
        while same - before > 1 {
            let middle = before.midpoint(same);
            if at(middle)?.as_ref() == Some(&task) {
                same = middle;
            } else {
                before = middle;
            }
        }
        previous = before;
    }
    Ok(earlier)
}

/// Where the work on a promise is heard of: at its task, and at whoever holds it or may take it up,
/// with each account above them that they would stop with.
fn places(
    ctx: &QueryCtx,
    promise: &Promise,
    task: &Task,
    holder: Option<AccountNumber>,
) -> Result<Vec<Path>, Error> {
    let mut accounts = BTreeSet::new();
    for account in promise.terms.takers.iter().copied().chain(holder) {
        let mut above = Some(account);
        while let Some(account) = above.filter(|account| accounts.insert(*account)) {
            above = manager_of(ctx, account)?;
        }
    }
    let mut places = vec![address(ctx, &task.kept_by, task.id.into())?];
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    for account in accounts {
        places.push(address(ctx, &identity, account)?);
    }
    Ok(places)
}

/// Listens where the work is heard of now, and nowhere it no longer is.
fn listen(
    ctx: &ExecCtx,
    promise: &Promise,
    work: &Work,
    task: &Task,
    holder: Option<AccountNumber>,
) -> Result<(), Error> {
    let kept_at = (promise.id, work.clone());
    let before = WORK_AT.get(ctx, &kept_at)?.unwrap_or_default();
    let now = places(ctx, promise, task, holder)?;
    if now == before {
        return Ok(());
    }
    for place in now.iter().filter(|place| !before.contains(place)) {
        hearing::hear(ctx, Which::Agreed, place, promise.id, Some(work.clone()))?;
    }
    for place in before.iter().filter(|place| !now.contains(place)) {
        hearing::leave(ctx, Which::Agreed, place, promise.id, Some(work.clone()))?;
    }
    WORK_AT.put(ctx, &kept_at, &now);
    Ok(())
}

pub(crate) fn leave(ctx: &ExecCtx, promise: PromiseId, work: &Work) -> Result<(), Error> {
    let kept_at = (promise, work.clone());
    for place in WORK_AT.get(ctx, &kept_at)?.unwrap_or_default() {
        hearing::leave(ctx, Which::Agreed, &place, promise, Some(work.clone()))?;
    }
    if work.is_none() {
        answer::leave(ctx, promise);
    }
    WORK_AT.remove(ctx, &kept_at);
    Ok(())
}

pub(crate) fn task_goes_on_under(
    ctx: &ExecCtx,
    before: PromiseId,
    promise: PromiseId,
) -> Result<(), Error> {
    let places = WORK_AT.get(ctx, &(before, None))?.unwrap_or_default();
    for place in &places {
        hearing::hear(ctx, Which::Agreed, place, promise, Some(None))?;
    }
    WORK_AT.put(ctx, &(promise, None), &places);
    answer::carry(ctx, before, promise)?;
    leave(ctx, before, &None)
}

/// Something happened at the task of a piece of work, or at an account it may stop with.
pub(crate) fn heard(ctx: &ExecCtx, id: PromiseId, work: &Work, time: u64) -> Result<(), Error> {
    let mut promise = promise(ctx, id)?;
    let task = match work {
        Some(address) => case(ctx, &promise, address)?.and_then(|case| case.task),
        None => promise.task,
    };
    let Some(task) = task_where_it_was_opened(ctx, id, work, task)? else {
        return Ok(());
    };
    let Some(over) = task.stands(ctx)?.and_then(|stands| stands.over) else {
        tend_apart(ctx, id, work.clone());
        return Ok(());
    };
    leave(ctx, id, work)?;
    match work {
        None => {
            promise.task = None;
            if promise.stands() == Stands::Broken {
                tend_apart(ctx, id, None);
            }
        }
        Some(case) => {
            let came = match over {
                Over::Done => Came::At(time),
                Over::Dropped => Came::Off(time),
            };
            counting::over(ctx, &mut promise, case, came, time)?;
        }
    }
    PROMISES.put(ctx, &id, &promise);
    Ok(())
}

/// Whether what begins under a promise is work somebody has to do, rather than a clock that runs on
/// what others do: only where its cases are done, and only while it is agreed to.
pub(crate) fn is_each_case(promise: &Promise) -> bool {
    let is_kept_to = matches!(promise.stands(), Stands::Kept | Stands::Broken);
    is_kept_to && matches!(promise.terms.measure, Measure::Done { .. })
}

pub(crate) async fn tend(ctx: &Ctx, id: PromiseId, case: Option<String>) -> Result<(), Error> {
    let promise = promise(ctx, id)?;
    match case {
        None => tend_a_break(ctx, promise).await,
        Some(address) if is_each_case(&promise) => {
            let address = hearing::kept(ctx, &address)?;
            tend_a_case(ctx, promise, address).await
        }
        Some(_) => Ok(()),
    }
}

async fn tend_a_break(ctx: &Ctx, as_it_broke: Promise) -> Result<(), Error> {
    let id = as_it_broke.id;
    let before = task_where_it_was_opened(ctx, id, &None, as_it_broke.task)?;
    let Some(n) = as_it_broke.broken else {
        return let_go(ctx, id, before).await;
    };
    let link = linked(ctx, telling::of_a_promise(ctx, id))?;
    let still_open = match before {
        Some(task) => unfinished(ctx, &task)?.map(|_| task),
        None => None,
    };
    let goes_on = still_open.is_some();
    let task = match still_open {
        Some(task) => task,
        None if is_nowhere_to_open(ctx) => return Ok(()),
        None => {
            let brief = brief_of_a_break(ctx, &as_it_broke, n, &link);
            let title = as_it_broke.terms.words.clone();
            let links = vec![link.clone()];
            open_and_listen(ctx, &as_it_broke, &None, title, links, brief).await?
        }
    };
    let broke = BREAKS.get(ctx, &(id, n))?;
    let is_its_own = |broke: &Break| goes_on && broke.task == Some(task.id);
    if let Some(mut broke) = broke.filter(|broke| !is_its_own(broke)) {
        if goes_on {
            answer::again(ctx, id)?;
        }
        broke.task = Some(task.id);
        BREAKS.put(ctx, &(id, n), &broke);
        TASK_AT.put(ctx, &(id, n), &address(ctx, &task.kept_by, task.id.into())?);
        let mut now = promise(ctx, id)?;
        now.task = Some(task.id);
        PROMISES.put(ctx, &id, &now);
        task.link(ctx, link).await?;
        let until = linked(ctx, telling::of_a_break(ctx, id, n))?;
        task.keep_open(ctx, until).await?;
    }
    hand_on(ctx, &as_it_broke, &None, &task).await
}

fn is_nowhere_to_open(ctx: &QueryCtx) -> bool {
    tasks_trait::seated(ctx).is_none()
}

fn linked(ctx: &QueryCtx, address: Option<String>) -> Result<String, Error> {
    let link = address.and_then(|address| telling::link(ctx, &address));
    link.ok_or_else(|| invalid("this network has no name of its own, so nothing here has a link"))
}

async fn open_and_listen(
    ctx: &Ctx,
    promise: &Promise,
    work: &Work,
    title: String,
    links: Vec<String>,
    brief: String,
) -> Result<Task, Error> {
    let owner = who_takes_it(ctx, &promise.terms.takers)?;
    let asked = tasks_trait::Work {
        title,
        brief,
        links,
        owner,
    };
    let task = Task::open(ctx, asked).await?;
    listen(ctx, promise, work, &task, owner)?;
    if work.is_none() {
        answer::asked(ctx, promise, &task, owner, Vec::new());
    }
    Ok(task)
}

fn unfinished(ctx: &QueryCtx, task: &Task) -> Result<Option<TaskStands>, Error> {
    Ok(task.stands(ctx)?.filter(|stands| stands.over.is_none()))
}

fn standing_of(ctx: &QueryCtx, account: Option<AccountNumber>) -> Result<Option<Standing>, Error> {
    let Some(account) = account else {
        return Ok(None);
    };
    Ok(standings(ctx, &[account])?.first().copied().flatten())
}

async fn hand_on(ctx: &Ctx, promise: &Promise, work: &Work, task: &Task) -> Result<(), Error> {
    let Some(TaskStands { owner: holder, .. }) = unfinished(ctx, task)? else {
        return Ok(());
    };
    listen(ctx, promise, work, task, holder)?;
    let asked = match work {
        None => answer::outstanding(ctx, promise.id, task, holder)?,
        Some(_) => None,
    };
    if holder.is_none() {
        return Ok(());
    }
    let acts = standing_of(ctx, holder)?;
    let (owner, passed) = match acts {
        Some(Standing::Active) => {
            let Some(asked) = asked else { return Ok(()) };
            let Some((next, passed)) = answer::passes(ctx, promise, task, asked)? else {
                return Ok(());
            };
            (Some(next), passed)
        }
        _ => {
            let left = match &asked {
                Some(asked) => next_active(ctx, promise, asked)?,
                None => None,
            };
            let owner = match left {
                Some(_) => left,
                None => who_takes_it(ctx, &promise.terms.takers)?,
            };
            let owner = match acts {
                Some(Standing::Suspended) => owner.or(holder),
                _ => owner,
            };
            (owner, asked.map(|a| a.passed).unwrap_or_default())
        }
    };
    if owner == holder {
        return Ok(());
    }
    listen(ctx, promise, work, task, owner)?;
    task.assign(ctx, owner).await?;
    if work.is_none() {
        answer::asked(ctx, promise, task, owner, passed);
    }
    Ok(())
}

/// What is over and nobody holds is done; whoever holds it was told, and finishes it.
async fn let_go(ctx: &Ctx, id: PromiseId, task: Option<Task>) -> Result<(), Error> {
    let Some(task) = task else {
        return Ok(());
    };
    let Some(TaskStands { owner: holder, .. }) = unfinished(ctx, &task)? else {
        return Ok(());
    };
    answer::outstanding(ctx, id, &task, holder)?;
    match standing_of(ctx, holder)? {
        Some(Standing::Active | Standing::Suspended) => Ok(()),
        Some(Standing::Revoked) | None => task.finish(ctx).await,
    }
}

async fn tend_a_case(ctx: &Ctx, promise: Promise, address: Path) -> Result<(), Error> {
    let id = promise.id;
    let Some(begun) = case(ctx, &promise, &address)? else {
        return Ok(());
    };
    let work = Some(address.clone());
    if begun.task.is_some() {
        return match task_where_it_was_opened(ctx, id, &work, begun.task)? {
            Some(task) => hand_on(ctx, &promise, &work, &task).await,
            None => Ok(()),
        };
    }
    if is_nowhere_to_open(ctx) {
        return Ok(());
    }
    let of_it = linked(ctx, telling::of_a_promise(ctx, id))?;
    let there = linked(ctx, Some(hearing::now(ctx, &address)?))?;
    let brief = brief_of_a_case(&promise, &begun, &there, &of_it);
    let title = match begun.said.trim() {
        "" => promise.terms.words.clone(),
        said => said.to_owned(),
    };
    let links = vec![there, of_it];
    let task = open_and_listen(ctx, &promise, &work, title, links, brief).await?;
    if let Some(begun) = case(ctx, &promise, &address)? {
        let task = Some(task.id);
        CASES.put(ctx, &(id, address), &Case { task, ..begun });
    }
    hand_on(ctx, &promise, &work, &task).await
}

fn why(promise: &Promise) -> String {
    match promise.terms.why.as_str() {
        "" => String::new(),
        why => format!("\n\n{why}"),
    }
}

fn brief_of_a_break(ctx: &QueryCtx, promise: &Promise, n: u64, link: &str) -> String {
    format!(
        "This workspace agreed to keep this: {}{}\n\n{} [The promise]({link}) shows each one that counted against it, where, and since when. Reply in this task to take it. While the promise is broken, after 15 minutes without a reply or work here, the task goes to the next available taker, if any. Find what changed and mend that, so that it holds again: this task can be finished once the promise itself is back, and not before. {} If it comes back by itself, say here what had broken it and what you did about that before you finish. If it can no longer be kept beside something else that was promised, look first for a way that keeps both; else propose it otherwise (promises Propose, with over {}) and say what that costs, and an owner of the workspace decides.",
        promise.terms.words,
        why(promise),
        telling::which_time(ctx, promise.id, n),
        telling::what_they_share(n),
        promise.id
    )
}

fn brief_of_a_case(promise: &Promise, case: &Case, there: &str, link: &str) -> String {
    let hours = case.due.saturating_sub(case.since) / (60 * 60 * crate::SECOND);
    let within = match hours {
        0 => "It counts as kept if it is done in its time".to_owned(),
        1 => "It counts as kept if it is done within an hour".to_owned(),
        hours => format!("It counts as kept if it is done within {hours} hours"),
    };
    format!(
        "[This]({there}) came in, and this workspace agreed to keep [this promise]({link}): {}{}\n\n{within}. Finish it as cancelled where there is nothing to do, and it is not counted.",
        promise.terms.words,
        why(promise)
    )
}
