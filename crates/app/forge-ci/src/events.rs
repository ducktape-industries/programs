//! What forge tells forge-ci, in two steps: forge's own write books each event for the next block
//! and reads no more than whether a push starts anything, which its caller is told; in that block a
//! call of its own acts on it, undone where it is refused, with a run that says why. Being off stops
//! what starts, never what ends.
use ::program::{Cause, Ctx, Error, ExecCtx, QueryCtx, unauthorized, wrong_state};
use awaits_contract::{Ending, Ends as _};
use forge_ci_contract::{Event, Op};
use forge_contract::{Verdict, Watched};
use scheduler_contract::{RunRefused, Schedule as _, When};

use crate::runs::Started;
use crate::state::{BOOKED, CHANGE_LANDED_AS, ENROLLED};
use crate::{asks, forge, keeps, lines, runs};

fn acts_on(ctx: &QueryCtx, event: &Watched) -> Result<bool, Error> {
    if let Some(started) = Started::of(event) {
        return may_start(ctx, &started);
    }
    match event {
        Watched::Left { repo, .. }
        | Watched::Closed { repo, .. }
        | Watched::Merged { repo, .. }
        | Watched::Reviewed {
            repo,
            verdict: Verdict::Approve,
            ..
        } => {
            let turned_on = ENROLLED.has(ctx, repo);
            Ok(turned_on || runs::ever_ran_in(ctx, repo)?)
        }
        _ => Ok(false),
    }
}

fn may_start(ctx: &QueryCtx, started: &Started) -> Result<bool, Error> {
    let repo = &started.repo;
    if ENROLLED.has(ctx, repo) {
        return Ok(true);
    }
    let would_wait_in_vain = match &started.event {
        Event::Dispatch { event_type } => format!(
            "dispatch {event_type} starts nothing in {repo}, since forge-ci is not turned on for it here"
        ),
        Event::Merge { .. } if !runs::wanted(ctx, repo)?.is_empty() => {
            format!("{repo} requires statuses of forge-ci, which is not turned on for it here")
        }
        _ => return Ok(false),
    };
    Err(wrong_state(format!(
        "{would_wait_in_vain}: whoever may change its settings turns it on with Enroll"
    )))
}

pub(crate) async fn happened(ctx: &Ctx, events: Vec<Watched>) -> Result<(), Error> {
    ctx.sent_by(&forge::program(ctx)?)?;
    let mut asked = Vec::new();
    let mut others = Vec::new();
    for event in events {
        if !acts_on(ctx, &event)? {
            continue;
        }
        match is_asked_for(ctx, &event) {
            true => asked.push(event),
            false => others.push(event),
        }
    }
    let starting: Vec<Started> = asked.iter().filter_map(Started::of).collect();
    let ask = match starting.is_empty() {
        true => {
            ctx.ending(Ending::Now)?;
            None
        }
        false => Some(asks::begin(ctx, &starting)?),
    };
    for event in others {
        book(ctx, None, event).await?;
    }
    for event in asked {
        book(ctx, ask, event).await?;
    }
    Ok(())
}

fn is_asked_for(ctx: &QueryCtx, event: &Watched) -> bool {
    match event {
        Watched::Opened { .. } | Watched::Dispatched { .. } => true,
        Watched::Moved { .. } | Watched::Head { .. } => starts_some(ctx, event).unwrap_or(true),
        _ => false,
    }
}

fn starts_some(ctx: &QueryCtx, event: &Watched) -> Result<bool, Error> {
    let Some(started) = Started::of(event) else {
        return Ok(false);
    };
    let into = match event {
        Watched::Head { repo, n, .. } => forge::change(ctx, repo, *n)?.1.target,
        _ => None,
    };
    runs::starts_some(ctx, &started, into.as_deref())
}

async fn book(ctx: &Ctx, ask: Option<u64>, event: Watched) -> Result<(), Error> {
    let me = ctx.env().program.clone();
    let next_block = ctx.env().height + 1;
    let started = Started::of(&event);
    match ask {
        None => ctx.schedule(next_block, me, &Op::Act { event }).await?,
        Some(ask) => {
            let told = RunRefused::told_as(|refused| Op::NotActed {
                ask,
                event: event.clone(),
                refused,
            });
            let act = Op::ActFor { ask, event };
            let when = When::Height(next_block);
            ctx.schedule_told(when, me, &act, told).await?
        }
    };
    if let Some(Started { repo, commit, .. }) = started {
        BOOKED.put(ctx, &(repo, commit), &next_block);
    }
    Ok(())
}

pub(crate) fn is_booked(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<bool, Error> {
    let at = BOOKED.get(ctx, &(repo.to_owned(), commit.to_owned()))?;
    Ok(at.is_some_and(|height| height > ctx.env().height))
}

pub(crate) fn from_itself(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    match env.sending_program()? == env.program {
        true => Ok(()),
        false => Err(unauthorized("only forge-ci itself takes this step")),
    }
}

pub(crate) fn in_its_own_run(ctx: &QueryCtx) -> Result<(), Error> {
    from_itself(ctx)?;
    match ctx.env().cause {
        Cause::Scheduled { .. } => Ok(()),
        _ => Err(unauthorized(
            "forge-ci acts on an event in its own scheduled run",
        )),
    }
}

fn no_longer_booked(ctx: &ExecCtx, event: &Watched) {
    if let Some(Started { repo, commit, .. }) = Started::of(event) {
        BOOKED.remove(ctx, &(repo, commit));
    }
}

pub(crate) async fn act(ctx: &Ctx, ask: Option<u64>, event: Watched) -> Result<(), Error> {
    in_its_own_run(ctx)?;
    no_longer_booked(ctx, &event);
    let runs = made(ctx, event).await?;
    match ask {
        Some(ask) => asks::acted(ctx, ask, &runs),
        None => Ok(()),
    }
}

pub(crate) fn not_acted(
    ctx: &ExecCtx,
    ask: u64,
    event: &Watched,
    refused: &RunRefused,
) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    no_longer_booked(ctx, event);
    let runs = match Started::of(event) {
        Some(started) => runs::unstarted(ctx, &started, &refused.refusal.sentence)?,
        None => Vec::new(),
    };
    asks::acted(ctx, ask, &runs)
}

pub(crate) async fn made(ctx: &Ctx, event: Watched) -> Result<Vec<u64>, Error> {
    let make = Op::Make {
        event: event.clone(),
    };
    let me = ctx.env().program.clone();
    match ctx.call(me, &make).await {
        Ok(runs) => Ok(runs),
        Err(refused) => match Started::of(&event) {
            Some(started) => runs::unstarted(ctx, &started, &refused.message),
            None => Err(refused),
        },
    }
}

pub(crate) fn make(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    from_itself(ctx)?;
    let runs = match (acts_on(ctx, event)?, Started::of(event)) {
        (false, _) => Vec::new(),
        (true, Some(started)) => start(ctx, started, event)?,
        (true, None) => {
            follow(ctx, event)?;
            Vec::new()
        }
    };
    ctx.set_return_data(abi::encode(&runs));
    Ok(())
}

/// What an event that starts nothing does to the runs that go.
fn follow(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    match event {
        Watched::Left {
            repo, n, reason, ..
        } => {
            let why = format!("superseded: change {n} left its merge line: {reason}");
            lines::end(ctx, repo, &Event::Merge { n: *n }, &why)
        }
        Watched::Reviewed {
            repo,
            n,
            verdict: Verdict::Approve,
            ..
        } => runs::approved(ctx, repo, *n),
        Watched::Closed { repo, n, .. } => {
            change_ended(ctx, repo, *n, &format!("superseded: change {n} closed"))
        }
        Watched::Merged { repo, n, oid, .. } => {
            CHANGE_LANDED_AS.put(ctx, &(repo.clone(), oid.clone()), n);
            change_ended(ctx, repo, *n, &format!("superseded: change {n} merged"))
        }
        _ => Ok(()),
    }
}

fn change_ended(ctx: &ExecCtx, repo: &str, n: u64, why: &str) -> Result<(), Error> {
    let its_lines = [Event::Updated { n }, Event::Merge { n }];
    for line in &its_lines {
        lines::end(ctx, repo, line, why)?;
    }
    keeps::change_ended(ctx, repo, n)
}

fn start(ctx: &ExecCtx, mut started: Started, event: &Watched) -> Result<Vec<u64>, Error> {
    let repo = &started.repo;
    let commit = &started.commit;
    started.target = match event {
        Watched::Moved {
            reference,
            old: Some(old),
            ..
        } => forge::beside(ctx, repo, commit, reference, old.clone())?,
        Watched::Opened { n, .. } | Watched::Head { n, .. } => {
            forge::target_of(ctx, repo, *n, commit)?
        }
        Watched::Staged { n, into, .. } => {
            if !forge::is_staged(ctx, repo, into, commit)? {
                return Ok(Vec::new());
            }
            forge::target_of(ctx, repo, *n, commit)?
        }
        _ => None,
    };
    runs::start(ctx, &started)
}
