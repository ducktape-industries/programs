//! How far along a task is: the stages whoever does it named, the one under way, and what a card
//! outside the app shows of the whole task.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use store::progress::{Over, Progress, StageMark, Tone};

use crate::rules::stored;
use crate::state::{STAGES, TASKS};
use crate::{Stages, Status, TaskId, TaskRow};

const END_STAYS_MS: u64 = 15 * 60 * 1000;

pub(crate) fn ended(status: Status) -> Option<(&'static str, Tone)> {
    match status {
        Status::Done => Some(("Done", Tone::Good)),
        Status::Cancelled => Some(("Cancelled", Tone::Quiet)),
        Status::Todo | Status::Active | Status::Waiting => None,
    }
}

pub(crate) fn way(ctx: &QueryCtx, id: TaskId) -> Result<Option<Stages>, Error> {
    let task = TASKS.get(ctx, &id)?;
    let done = task.is_some_and(|task| task.status == Status::Done);
    let stages = STAGES.get(ctx, &id)?;
    Ok(stages.map(|stages| match done {
        true => Stages {
            at: u32::try_from(stages.all.len()).unwrap_or(u32::MAX),
            ..stages
        },
        false => stages,
    }))
}

fn worded(text: String, what: &str) -> Result<String, Error> {
    let text = text.trim().to_owned();
    match text.is_empty() {
        true => Err(invalid(format!("a stage's {what} is not blank"))),
        false => Ok(text),
    }
}

fn named(stage: StageMark) -> Result<StageMark, Error> {
    Ok(StageMark {
        name: worded(stage.name, "name")?,
        icon: (stage.icon).map(|icon| worded(icon, "icon")).transpose()?,
        color: stage.color,
    })
}

pub(crate) fn set_stages(
    ctx: &ExecCtx,
    id: TaskId,
    all: Vec<StageMark>,
    at: u32,
) -> Result<(), Error> {
    let task = stored(ctx, id)?;
    let all = all.into_iter().map(named).collect::<Result<Vec<_>, _>>()?;
    keep(ctx, &task, Stages { all, at })
}

pub(crate) fn reach_stage(ctx: &ExecCtx, id: TaskId, at: u32) -> Result<(), Error> {
    let task = stored(ctx, id)?;
    let Some(stages) = STAGES.get(ctx, &id)? else {
        return Err(wrong_state(format!(
            "task {id} has no stages: SetStages names them"
        )));
    };
    keep(ctx, &task, Stages { at, ..stages })
}

fn keep(ctx: &ExecCtx, task: &TaskRow, stages: Stages) -> Result<(), Error> {
    let past_the_end = u32::try_from(stages.all.len()).is_ok_and(|all| stages.at > all);
    if past_the_end {
        return Err(invalid(format!(
            "there is no stage {} of {}",
            stages.at,
            stages.all.len()
        )));
    }
    let was = STAGES.get(ctx, &task.id)?;
    let now = Some(stages).filter(|stages| !stages.all.is_empty());
    if was == now {
        return Ok(());
    }
    match now {
        Some(stages) => STAGES.put(ctx, &task.id, &stages),
        None => STAGES.remove(ctx, &task.id),
    }
    crate::heard::announce_progress(ctx, task)
}

pub(crate) fn progress(ctx: &QueryCtx, task: TaskRow) -> Result<Progress, Error> {
    let stages = way(ctx, task.id)?.unwrap_or_default();
    let over = ended(task.status).map(|(word, tone)| Over {
        word: word.to_owned(),
        tone,
        stays: END_STAYS_MS,
    });
    Ok(Progress {
        title: task.title,
        who: task.owner,
        line: task.now,
        stages: stages.all,
        at: stages.at,
        running: None,
        over,
    })
}
