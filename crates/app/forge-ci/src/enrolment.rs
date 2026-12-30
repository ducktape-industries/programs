//! Turning a repository's workflows on and off, by whoever forge lets change its settings, and what
//! is said of a change whose workflow files never ran: forge-ci is off, or missed them, and `start`
//! runs them. `arrived` is what it asks forge a block later, when the forge it came with runs.
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, invalid, unauthorized, wrong_state};
use awaits_contract::{Ending, Ends as _};
use forge_ci_contract::{Enrolment, Event, Unstarted};
use forge_contract::{Change, ChangeState, Right, Watched};
use scheduler_contract::next_block;

use crate::forge::{File, Heads};
use crate::state::{ENROLLED, LAST_RUN};
use crate::workflow::WORKFLOWS;
use crate::{asks, checks, events, forge, hearing};

fn owner_of(repo: &str) -> String {
    format!("the owner of {repo} (forge's Access)")
}

fn whoever_may_turn_it(ctx: &ExecCtx, repo: &str) -> Result<u64, Error> {
    let by = ctx.sender_account()?;
    match forge::admits(ctx, repo, by, Right::Settings)? {
        true => Ok(by),
        false => Err(unauthorized(format!(
            "only an account that may change {repo}'s settings in forge turns its workflows on or off. {}",
            ctx.env().ask_to_sign(&owner_of(repo), "this op")
        ))),
    }
}

pub(crate) fn arrived(ctx: &ExecCtx) -> Result<(), Error> {
    let forge = forge::program(ctx)?;
    let left_from_its_own_checks = forge_contract::Op::LetChecksGo {
        after: None,
        limit: forge::EACH_PAGE,
    };
    next_block(ctx, &forge, &left_from_its_own_checks)
}

pub(crate) async fn enroll(ctx: &Ctx, repo: String, change: Option<u64>) -> Result<(), Error> {
    let by = whoever_may_turn_it(ctx, &repo)?;
    let was_on = ENROLLED.has(ctx, &repo);
    if !was_on {
        let files = its_workflows(ctx, &repo)?;
        let height = ctx.env().height;
        ENROLLED.put(ctx, &repo, &Enrolment { by, height });
        hearing::follow(ctx, &repo, &files)?;
    }
    let named = change.filter(|_| !was_on);
    let startable = match named {
        Some(n) => startable(ctx, &repo, n)?,
        None => None,
    };
    let started = match startable {
        Some(startable) => start_change(ctx, repo, startable, by).await?,
        None => {
            ctx.ending(Ending::Now)?;
            0
        }
    };
    ctx.set_return_data(abi::encode(&started));
    Ok(())
}

fn its_workflows(ctx: &QueryCtx, repo: &str) -> Result<Vec<File>, Error> {
    let Some(head) = forge::newest(ctx, repo)? else {
        return Ok(Vec::new());
    };
    let files = forge::workflows_of(ctx, repo, &head, None)?;
    for file in &files {
        let Err(why) = &file.workflow else {
            continue;
        };
        return Err(invalid(format!(
            "{WORKFLOWS}/{} at {repo}'s newest commit does not read, so nothing in it would run: {why}. Mend it as \"A workflow file\" in this program's guide shows one whole, then turn it on",
            file.name
        )));
    }
    Ok(files)
}

pub(crate) fn withdraw(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    whoever_may_turn_it(ctx, repo)?;
    ENROLLED.remove(ctx, &repo.to_owned());
    hearing::turned_off(ctx, repo)?;
    let why = format!("superseded: forge-ci was turned off for {repo}");
    checks::end_repository(ctx, repo, &why)
}

pub(crate) async fn start(ctx: &Ctx, repo: String, change: u64) -> Result<(), Error> {
    let by = may_run(ctx, &repo)?;
    let startable = startable(ctx, &repo, change)?.ok_or_else(|| {
        wrong_state(format!(
            "change {change} of {repo} has no head to check: it is merged or closed, or its branch is gone. Rerun runs one of the checks it had again"
        ))
    })?;
    let started = start_change(ctx, repo, startable, by).await?;
    ctx.set_return_data(abi::encode(&started));
    Ok(())
}

struct Startable {
    n: u64,
    change: Change,
    head: String,
}

fn startable(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<Startable>, Error> {
    let (change, heads) = forge::change(ctx, repo, n)?;
    let head = heads.source.filter(|_| is_open(&change));
    Ok(head.map(|head| Startable { n, change, head }))
}

async fn start_change(
    ctx: &Ctx,
    repo: String,
    Startable { n, change, head }: Startable,
    by: u64,
) -> Result<u64, Error> {
    let before = LAST_RUN.get(ctx)?.unwrap_or_default();
    let opened = Watched::Opened {
        repo: repo.clone(),
        n,
        from: change.from,
        into: change.into,
        head: head.clone(),
        by: Principal::Account(by),
    };
    let runs = events::made(ctx, opened).await?;
    asks::begin_with(ctx, &repo, &head, &Event::Opened { n }, &runs)?;
    Ok(LAST_RUN.get(ctx)?.unwrap_or_default() - before)
}

pub(crate) fn unstarted(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<Unstarted>, Error> {
    let (change, heads) = forge::change(ctx, repo, n)?;
    let is_off = !ENROLLED.has(ctx, &repo.to_owned());
    let unstarted = match is_off {
        true => holds_workflows(ctx, repo, &change, heads)?.then_some(Unstarted::Off),
        false => missed(ctx, repo, n, &change, heads)?.then_some(Unstarted::Missed),
    };
    Ok(unstarted)
}

fn holds_workflows(
    ctx: &QueryCtx,
    repo: &str,
    change: &Change,
    heads: Heads,
) -> Result<bool, Error> {
    let into = heads.target.filter(|_| is_open(change));
    let merged = change.merged_heads.as_ref();
    let Some(head) = merged.map(|heads| heads.source.clone()).or(heads.source) else {
        return Ok(false);
    };
    let files = forge::workflows_of(ctx, repo, &head, into.as_deref())?;
    Ok(!files.is_empty())
}

fn missed(
    ctx: &QueryCtx,
    repo: &str,
    n: u64,
    change: &Change,
    heads: Heads,
) -> Result<bool, Error> {
    let Some(head) = heads.source.filter(|_| is_open(change)) else {
        return Ok(false);
    };
    let ran = forge::checked(ctx, repo, &head)?;
    let ran_or_about_to = ran || events::is_booked(ctx, repo, &head)?;
    if ran_or_about_to {
        return Ok(false);
    }
    let files = forge::workflows_of(ctx, repo, &head, heads.target.as_deref())?;
    Ok(files
        .iter()
        .any(|file| file.starts_on(&Event::Opened { n })))
}

fn is_open(change: &Change) -> bool {
    change.state == ChangeState::Open
}

pub(crate) fn may_run(ctx: &ExecCtx, repo: &str) -> Result<u64, Error> {
    let by = ctx.sender_account()?;
    if !ENROLLED.has(ctx, &repo.to_owned()) {
        return Err(wrong_state(format!(
            "forge-ci is not turned on for {repo} here: whoever may change its settings turns it on with Enroll"
        )));
    }
    if !forge::admits(ctx, repo, by, Right::Push)? {
        return Err(unauthorized(format!(
            "only an account that may push to {repo} starts its checks. {}",
            ctx.env().ask_to_sign(&owner_of(repo), "this op")
        )));
    }
    Ok(by)
}
