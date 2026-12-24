//! The line a run stands on (a branch, a dispatch's name, a change, a change's merge line), when it
//! gives way (at once to a newer event there, save a started run of a push or a dispatch, which goes
//! on until a newer run of its file passes or replaces it) and when a run that waited for it goes.
use ::program::{Error, ExecCtx, QueryCtx};
use forge_ci_contract::Event;

use crate::checks::{ended_all, go, supersede};
use crate::runs::{Started, branch, short};
use crate::state::{CheckRow, RUNS_ON_LINE, RUNS_WAITING, RunRow, load_run, of_run};

fn line(repo: &str, event: &Event) -> Option<(String, Vec<u8>)> {
    let line = match event {
        Event::Push { reference } => reference.clone(),
        Event::Dispatch { event_type } => format!("dispatch/{event_type}").into_bytes(),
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

pub(crate) fn one_under_way(
    ctx: &QueryCtx,
    standing: &[RunRow],
    file: &str,
) -> Result<bool, Error> {
    for run in standing {
        let goes_to_its_end = run.goes_on && run.workflow == file;
        if goes_to_its_end && under_way(&of_run(ctx, run.id)?) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn next_goes(ctx: &ExecCtx, moved: &RunRow) -> Result<(), Error> {
    let standing = standing(ctx, &moved.repo, &moved.event)?;
    if one_under_way(ctx, &standing, &moved.workflow)? {
        return Ok(());
    }
    for run in standing {
        if run.workflow == moved.workflow && RUNS_WAITING.has(ctx, &run.id) {
            RUNS_WAITING.remove(ctx, &run.id);
            go(ctx, &run)?;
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
        let goes_to_its_end = under_way(&of_run(ctx, run.id)?) && !taken_whole(&run, newest);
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
