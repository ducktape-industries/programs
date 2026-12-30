//! The line a run stands on (a branch, a dispatch's name, a change, a change's merge line), when it
//! gives way (at once to a newer event there, save a push's or a dispatch's run once it started, and a
//! push's that newer runs of its file wait for) and when a run that waited for it goes.
use ::program::{Error, ExecCtx, QueryCtx};
use forge_ci_contract::Event;

use crate::checks::{ended_all, supersede};
use crate::runs::{Started, branch, its_turn, short, tell_its_squash};
use crate::state::{CheckRow, RUNS_ON_LINE, RUNS_WAITING, RunRow, load_run, of_run};

fn line(repo: &str, event: &Event) -> Option<(String, Vec<u8>)> {
    let line = match event {
        Event::Push { reference } => reference.clone(),
        Event::Dispatch { event_type } => format!("dispatch/{event_type}").into_bytes(),
        Event::Announced { address } => format!("announced/{address}").into_bytes(),
        Event::Opened { n } | Event::Updated { n } => format!("change/{n}").into_bytes(),
        Event::Merge { n } => format!("merge/{n}").into_bytes(),
        Event::Trigger => return None,
    };
    Some((repo.to_owned(), line))
}

pub(crate) fn enter(ctx: &ExecCtx, run: &RunRow) {
    if let Some((repo, line)) = line(&run.repo, &run.event) {
        RUNS_ON_LINE.insert(ctx, &(repo, line, run.id));
    }
}

pub(crate) fn holds(ctx: &QueryCtx, run: &RunRow) -> bool {
    line(&run.repo, &run.event)
        .is_none_or(|(repo, line)| RUNS_ON_LINE.has(ctx, &(repo, line, run.id)))
}

pub(crate) fn standing(ctx: &QueryCtx, repo: &str, event: &Event) -> Result<Vec<RunRow>, Error> {
    let Some(on) = line(repo, event) else {
        return Ok(Vec::new());
    };
    let standing = RUNS_ON_LINE.scan(ctx, RUNS_ON_LINE.prefix_of(&on))?;
    let runs = standing.into_iter().map(|(_, _, id)| load_run(ctx, id));
    runs.collect()
}

fn taken_whole(run: &RunRow, by: &[RunRow]) -> bool {
    let its_file_takes_it = |new: &RunRow| new.workflow == run.workflow && !new.goes_on;
    !run.goes_on || by.iter().any(its_file_takes_it)
}

fn under_way(checks: &[CheckRow]) -> bool {
    checks.iter().any(|check| check.started.is_some()) && !ended_all(checks)
}

fn waited_for(ctx: &QueryCtx, run: &RunRow) -> Result<bool, Error> {
    let checks = of_run(ctx, run.id)?;
    let pushed = matches!(run.event, Event::Push { .. });
    let handed_on = pushed && !RUNS_WAITING.has(ctx, &run.id) && !ended_all(&checks);
    Ok(run.goes_on && (handed_on || under_way(&checks)))
}

pub(crate) fn one_ahead(ctx: &QueryCtx, standing: &[RunRow], file: &str) -> Result<bool, Error> {
    for run in standing {
        if run.workflow == file && waited_for(ctx, run)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The runs of the squash the line tests of the change that wait for what `head`, a run at the
/// change's head, says of their file.
pub(crate) fn squashes_waiting_on(ctx: &QueryCtx, head: &RunRow) -> Result<Vec<RunRow>, Error> {
    let (Event::Opened { n } | Event::Updated { n }) = head.event else {
        return Ok(Vec::new());
    };
    let mut squashes = standing(ctx, &head.repo, &Event::Merge { n })?;
    squashes.retain(|run| run.workflow == head.workflow && waits_for_its_head(ctx, run));
    Ok(squashes)
}

/// Whether a squash's run waits, which it does for its change's head alone: only a push's run or a
/// dispatch's `goes_on`, so only theirs is waited for by the next.
pub(crate) fn waits_for_its_head(ctx: &QueryCtx, run: &RunRow) -> bool {
    matches!(run.event, Event::Merge { .. }) && RUNS_WAITING.has(ctx, &run.id)
}

pub(crate) fn a_merge_waits(ctx: &QueryCtx, run: &RunRow) -> Result<bool, Error> {
    let is_a_squash = matches!(run.event, Event::Merge { .. });
    Ok(is_a_squash || run.approved.0 || !squashes_waiting_on(ctx, run)?.is_empty())
}

pub(crate) fn next_goes(ctx: &ExecCtx, moved: &RunRow) -> Result<(), Error> {
    match moved.event {
        Event::Opened { n } | Event::Updated { n } => return tell_its_squash(ctx, moved, n),
        Event::Merge { .. } => return Ok(()),
        Event::Push { .. } | Event::Dispatch { .. } | Event::Trigger | Event::Announced { .. } => {}
    }
    let standing = standing(ctx, &moved.repo, &moved.event)?;
    if one_ahead(ctx, &standing, &moved.workflow)? {
        return Ok(());
    }
    for run in standing {
        if run.workflow == moved.workflow && RUNS_WAITING.has(ctx, &run.id) {
            its_turn(ctx, run)?;
        }
    }
    Ok(())
}

pub(crate) fn give_way(
    ctx: &ExecCtx,
    standing: Vec<RunRow>,
    newest: &[RunRow],
    started: &Started,
) -> Result<(), Error> {
    let why = taken_by(started);
    for run in standing {
        let is_newest = newest.iter().any(|new| new.id == run.id);
        if is_newest {
            continue;
        }
        let waits = |new: &RunRow| new.workflow == run.workflow && RUNS_WAITING.has(ctx, &new.id);
        let goes_to_its_end = match newest.iter().any(waits) {
            true => waited_for(ctx, &run)?,
            false => under_way(&of_run(ctx, run.id)?) && !taken_whole(&run, newest),
        };
        if !goes_to_its_end {
            leave(ctx, &run, &why, Some(&started.commit))?;
        }
    }
    Ok(())
}

pub(crate) fn given_up(ctx: &QueryCtx, run: &RunRow) -> Result<bool, Error> {
    let newer = standing(ctx, &run.repo, &run.event)?;
    Ok(!holds(ctx, run) && taken_whole(run, &newer))
}

fn taken_by(started: &Started) -> String {
    let at = short(&started.commit);
    match &started.event {
        Event::Push { reference } => {
            format!("superseded by a push of {at} to {}", branch(reference))
        }
        Event::Dispatch { event_type } => {
            format!("superseded by a dispatch of {event_type} at {at}")
        }
        Event::Opened { n } | Event::Updated { n } => {
            format!("superseded by change {n}'s head {at}")
        }
        Event::Merge { n } => format!("superseded by change {n}'s squash {at}"),
        Event::Trigger => format!("superseded by a trigger at {at}"),
        Event::Announced { address } => {
            format!("superseded by something newer announced at {address}")
        }
    }
}

pub(crate) fn passed_whole(ctx: &ExecCtx, passed: &RunRow) -> Result<(), Error> {
    let at = short(&passed.commit);
    let why = format!("superseded: {} passed whole on {at}", passed.workflow);
    for run in standing(ctx, &passed.repo, &passed.event)? {
        let overtaken = run.id < passed.id && run.workflow == passed.workflow;
        if overtaken {
            leave(ctx, &run, &why, Some(&passed.commit))?;
        }
    }
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, repo: &str, event: &Event, why: &str) -> Result<(), Error> {
    for run in standing(ctx, repo, event)? {
        leave(ctx, &run, why, None)?;
    }
    Ok(())
}

fn leave(ctx: &ExecCtx, run: &RunRow, why: &str, by: Option<&str>) -> Result<(), Error> {
    RUNS_WAITING.remove(ctx, &run.id);
    supersede(ctx, run, why, by)?;
    if let Some((repo, line)) = line(&run.repo, &run.event) {
        RUNS_ON_LINE.remove(ctx, &(repo, line, run.id));
    }
    Ok(())
}
