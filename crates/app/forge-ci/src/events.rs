//! What forge tells forge-ci, in two steps: forge's own write only books the event for the next
//! block, so a push pays for no more; in that block a call of its own acts on it, undone where it
//! is refused, with a run that says why. Being off stops what starts, never what ends.
use ::program::{Cause, Ctx, Error, ExecCtx, QueryCtx, unauthorized, wrong_state};
use forge_ci_contract::{Event, Op};
use forge_contract::Watched;
use scheduler_contract::Schedule as _;

use crate::runs::Started;
use crate::state::{BOOKED, CHANGE_LANDED_AS, ENROLLED};
use crate::{forge, keeps, lines, runs};

fn acts_on(ctx: &QueryCtx, event: &Watched) -> Result<bool, Error> {
    if let Some(started) = Started::of(event) {
        return may_start(ctx, &started);
    }
    match event {
        Watched::Left { repo, .. }
        | Watched::Closed { repo, .. }
        | Watched::Merged { repo, .. } => {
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
    let staged = matches!(started.event, Event::Merge { .. });
    let line_would_wait_for_ci = staged && !runs::wanted(ctx, repo)?.is_empty();
    match line_would_wait_for_ci {
        false => Ok(false),
        true => Err(wrong_state(format!(
            "{repo} requires statuses of forge-ci, which is not turned on for it here: whoever may change its settings turns it on with Enroll"
        ))),
    }
}

pub(crate) async fn heard(ctx: &Ctx, event: Watched) -> Result<(), Error> {
    ctx.sent_by(&forge::program(ctx)?)?;
    if !acts_on(ctx, &event)? {
        return Ok(());
    }
    let me = ctx.env().program.clone();
    let next_block = ctx.env().height + 1;
    let started = Started::of(&event);
    ctx.schedule(next_block, me, &Op::Act { event }).await?;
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

pub(crate) async fn act(ctx: &Ctx, event: Watched) -> Result<(), Error> {
    from_itself(ctx)?;
    if !matches!(ctx.env().cause, Cause::Scheduled { .. }) {
        return Err(unauthorized(
            "forge-ci acts on an event in its own scheduled run",
        ));
    }
    if let Some(Started { repo, commit, .. }) = Started::of(&event) {
        BOOKED.remove(ctx, &(repo, commit));
    }
    made(ctx, event).await
}

pub(crate) async fn made(ctx: &Ctx, event: Watched) -> Result<(), Error> {
    let make = Op::Make {
        event: event.clone(),
    };
    let me = ctx.env().program.clone();
    match ctx.call_raw(me, abi::encode(&make)).await {
        Ok(_) => Ok(()),
        Err(refused) => match Started::of(&event) {
            Some(started) => runs::unstarted(ctx, &started, &refused.message),
            None => Err(refused),
        },
    }
}

pub(crate) fn make(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    from_itself(ctx)?;
    if !acts_on(ctx, event)? {
        return Ok(());
    }
    if let Some(started) = Started::of(event) {
        return start(ctx, started, event);
    }
    match event {
        Watched::Left {
            repo, n, reason, ..
        } => {
            let why = format!("superseded: change {n} left its merge line: {reason}");
            lines::end(ctx, repo, &Event::Merge { n: *n }, &why)
        }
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

fn start(ctx: &ExecCtx, mut started: Started, event: &Watched) -> Result<(), Error> {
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
            let still_staged = forge::staged(ctx, repo, into)?.as_ref() == Some(commit);
            if !still_staged {
                return Ok(());
            }
            forge::target_of(ctx, repo, *n, commit)?
        }
        _ => None,
    };
    runs::start(ctx, &started)
}
