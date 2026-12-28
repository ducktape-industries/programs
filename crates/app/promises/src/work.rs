//! The work on a promise: the task its breaking opened, which stays open until it is back, or, where
//! its cases are work themselves, the task of each. Tend brings either in line with how things
//! stand, whoever sends it and however often: opened where there is none, handed on where its holder
//! acts no more, done where nobody holds what is over.
use std::collections::BTreeSet;

use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, QueryCtx, invalid, not_found, unexpected_reply,
};
use identity_contract::Standing;
use scheduler_contract::run_apart;
use task_contract::{Op as Tasks, Status, TaskRow};

use crate::state::{BREAKS, CASES, PROMISES, Path, WORK_AT, Work, case, promise};
use crate::{
    Came, Case, Measure, Op, Promise, PromiseId, Stands, TaskId, Which, counting, hearing, telling,
};

const TASK: &str = task_contract::PROGRAM;
const IDENTITY: &str = identity_contract::PROGRAM;

pub(crate) fn tend_apart(ctx: &ExecCtx, promise: PromiseId, case: Work) {
    let tend = Op::Tend { promise, case };
    run_apart(ctx, ctx.env().program.clone(), abi::encode(&tend));
}

fn standings(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<Option<Standing>>, Error> {
    let asked = identity_contract::Query::Standings {
        accounts: accounts.to_vec(),
    };
    match ctx.query(IDENTITY, &asked)? {
        identity_contract::Reply::Standings(standings) => Ok(standings),
        other => Err(unexpected_reply(IDENTITY, "Standings", &other)),
    }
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

fn row(ctx: &QueryCtx, task: TaskId) -> Result<Option<TaskRow>, Error> {
    match ctx.query(TASK, &task_contract::Query::Task { task })? {
        task_contract::Reply::Task(row) => Ok(row),
        other => Err(unexpected_reply(TASK, "Task", &other)),
    }
}

fn manager_of(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    match ctx.query(IDENTITY, &identity_contract::Query::Profile { number })? {
        identity_contract::Reply::Profile(profile) => {
            Ok(profile.and_then(|profile| match profile.kind {
                identity_contract::Kind::Program { manager, .. } => Some(manager),
                _ => None,
            }))
        }
        other => Err(unexpected_reply(IDENTITY, "Profile", &other)),
    }
}

/// Where the work on a promise is heard of: at its task, and at whoever holds it or may take it up,
/// with each account above them that they would stop with.
fn places(
    ctx: &QueryCtx,
    promise: &Promise,
    task: TaskId,
    holder: Option<AccountNumber>,
) -> Result<Vec<Path>, Error> {
    let at = |program: &str, id: String| {
        let address = ducklink::path(program, &[&id]).unwrap_or_default();
        hearing::kept(ctx, &address)
    };
    let mut accounts = BTreeSet::new();
    for account in promise.terms.takers.iter().copied().chain(holder) {
        let mut above = Some(account);
        while let Some(account) = above.filter(|account| accounts.insert(*account)) {
            above = manager_of(ctx, account)?;
        }
    }
    let mut places = vec![at(TASK, task.to_string())?];
    for account in accounts {
        places.push(at(IDENTITY, account.to_string())?);
    }
    Ok(places)
}

/// Listens where the work is heard of now, and nowhere it no longer is.
fn listen(
    ctx: &ExecCtx,
    promise: &Promise,
    work: &Work,
    task: TaskId,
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
    WORK_AT.remove(ctx, &kept_at);
    Ok(())
}

/// Something happened at the task of a piece of work, or at an account it may stop with.
pub(crate) fn heard(ctx: &ExecCtx, id: PromiseId, work: &Work, time: u64) -> Result<(), Error> {
    let mut promise = promise(ctx, id)?;
    let task = match work {
        Some(address) => case(ctx, &promise, address)?.and_then(|case| case.task),
        None => promise.task,
    };
    let Some(task) = task else {
        return Ok(());
    };
    let finished = row(ctx, task)?.filter(|row| row.status.is_finished());
    let Some(finished) = finished else {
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
            let came = match finished.status {
                Status::Done => Came::At(time),
                _ => Came::Off(time),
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
    let runs_tasks = ctx.code_of(TASK)?.is_some();
    if !runs_tasks {
        return Ok(());
    }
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
    let Some(n) = as_it_broke.broken else {
        return let_go(ctx, as_it_broke.task).await;
    };
    let link = linked(ctx, telling::of_a_promise(ctx, id))?;
    let still_open = match as_it_broke.task {
        Some(task) => row(ctx, task)?.filter(|row| !row.status.is_finished()),
        None => None,
    };
    let task = match still_open {
        Some(row) => row.id,
        None => {
            let brief = brief_of_a_break(&as_it_broke, n, &link);
            let title = as_it_broke.terms.words.clone();
            open(ctx, &as_it_broke, title, vec![link.clone()], brief).await?
        }
    };
    let broke = BREAKS.get(ctx, &(id, n))?;
    if let Some(mut broke) = broke.filter(|broke| broke.task != Some(task)) {
        broke.task = Some(task);
        BREAKS.put(ctx, &(id, n), &broke);
        let mut now = promise(ctx, id)?;
        now.task = Some(task);
        PROMISES.put(ctx, &id, &now);
        ctx.call::<_, ()>(TASK, &Tasks::Link { task, link }).await?;
        let until = Some(linked(ctx, telling::of_a_break(ctx, id, n))?);
        ctx.call::<_, ()>(TASK, &Tasks::KeepOpen { task, until })
            .await?;
    }
    hand_on(ctx, &as_it_broke, &None, task).await
}

fn linked(ctx: &QueryCtx, address: Option<String>) -> Result<String, Error> {
    let link = address.and_then(|address| telling::link(ctx, &address));
    link.ok_or_else(|| invalid("this network has no name of its own, so nothing here has a link"))
}

async fn open(
    ctx: &Ctx,
    promise: &Promise,
    title: String,
    links: Vec<String>,
    brief: String,
) -> Result<TaskId, Error> {
    let open = Tasks::Open {
        title,
        owner: who_takes_it(ctx, &promise.terms.takers)?,
        requester: None,
        now: String::new(),
        links,
        brief,
    };
    ctx.call(TASK, &open).await
}

fn held(ctx: &QueryCtx, task: TaskId) -> Result<Option<(TaskRow, Option<Standing>)>, Error> {
    let open = row(ctx, task)?.filter(|row| !row.status.is_finished());
    let Some(row) = open else {
        return Ok(None);
    };
    let holder = match row.owner {
        Some(owner) => standings(ctx, &[owner])?.first().copied().flatten(),
        None => None,
    };
    Ok(Some((row, holder)))
}

/// A task stays with whoever holds it while they act, and goes to the next who does once they are
/// suspended or revoked. One that somebody put down stays without a holder, and is seen so.
async fn hand_on(ctx: &Ctx, promise: &Promise, work: &Work, task: TaskId) -> Result<(), Error> {
    let Some((row, holder)) = held(ctx, task)? else {
        return Ok(());
    };
    listen(ctx, promise, work, task, row.owner)?;
    let next = who_takes_it(ctx, &promise.terms.takers)?;
    let owner = match (row.owner, holder) {
        (None, _) | (_, Some(Standing::Active)) => return Ok(()),
        (Some(_), Some(Standing::Suspended)) => next.or(row.owner),
        (Some(_), Some(Standing::Revoked) | None) => next,
    };
    if owner == row.owner {
        return Ok(());
    }
    listen(ctx, promise, work, task, owner)?;
    ctx.call(TASK, &Tasks::Assign { task, owner }).await
}

/// What is over and nobody holds is done; whoever holds it was told, and finishes it.
async fn let_go(ctx: &Ctx, task: Option<TaskId>) -> Result<(), Error> {
    let Some(task) = task else {
        return Ok(());
    };
    let Some((_, holder)) = held(ctx, task)? else {
        return Ok(());
    };
    match holder {
        Some(Standing::Active | Standing::Suspended) => Ok(()),
        Some(Standing::Revoked) | None => {
            let status = Status::Done;
            ctx.call(TASK, &Tasks::SetStatus { task, status }).await
        }
    }
}

async fn tend_a_case(ctx: &Ctx, promise: Promise, address: Path) -> Result<(), Error> {
    let id = promise.id;
    let Some(begun) = case(ctx, &promise, &address)? else {
        return Ok(());
    };
    let work = Some(address.clone());
    if let Some(task) = begun.task {
        return hand_on(ctx, &promise, &work, task).await;
    }
    let of_it = linked(ctx, telling::of_a_promise(ctx, id))?;
    let there = linked(ctx, Some(hearing::now(ctx, &address)?))?;
    let brief = brief_of_a_case(&promise, &begun, &there, &of_it);
    let title = match begun.said.trim() {
        "" => promise.terms.words.clone(),
        said => said.to_owned(),
    };
    let task = open(ctx, &promise, title, vec![there, of_it], brief).await?;
    if let Some(begun) = case(ctx, &promise, &address)? {
        let task = Some(task);
        CASES.put(ctx, &(id, address), &Case { task, ..begun });
    }
    hand_on(ctx, &promise, &work, task).await
}

fn why(promise: &Promise) -> String {
    match promise.terms.why.as_str() {
        "" => String::new(),
        why => format!("\n\n{why}"),
    }
}

fn brief_of_a_break(promise: &Promise, n: u64, link: &str) -> String {
    format!(
        "This network agreed to keep this: {}{}\n\nIt broke, for the {} time. [The promise]({link}) shows each one that counted against it, where, and since when. Find what changed and mend that, so that it holds again: this task can be finished once the promise itself is back, and not before. If it comes back by itself, say here what had broken it and what you did about that before you finish. If it can no longer be kept beside something else that was promised, look first for a way that keeps both; else propose it otherwise (promises Propose, with over {}) and say what that costs, and an owner of the network decides.",
        promise.terms.words,
        why(promise),
        nth(n),
        promise.id
    )
}

fn nth(n: u64) -> String {
    let ending = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{ending}")
}

fn brief_of_a_case(promise: &Promise, case: &Case, there: &str, link: &str) -> String {
    let hours = case.due.saturating_sub(case.since) / (60 * 60 * crate::SECOND);
    let within = match hours {
        0 => "It counts as kept if it is done in its time".to_owned(),
        1 => "It counts as kept if it is done within an hour".to_owned(),
        hours => format!("It counts as kept if it is done within {hours} hours"),
    };
    format!(
        "[This]({there}) came in, and this network agreed to keep [this promise]({link}): {}{}\n\n{within}. Finish it as cancelled where there is nothing to do, and it is not counted.",
        promise.terms.words,
        why(promise)
    )
}
