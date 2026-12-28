//! How far along a task is: the stages whoever does it named, the one under way, and what a card
//! outside the app shows of the whole task. Stages written, or one reached, over others than their
//! writer read are refused with the ones that stand.
use ::program::{Error, ExecCtx, QueryCtx, invalid, stale, wrong_state};
use abi::open::{Later, Open};
use conversations_contract::{naming_mentions, parse_message, plain_text};
use identity_contract::CallsAccount as _;
use store::drawn::PanelDrawn;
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

pub(crate) fn write_stages(
    ctx: &ExecCtx,
    id: TaskId,
    all: Vec<StageMark>,
    at: u32,
    over: Option<Stages>,
) -> Result<(), Error> {
    stored(ctx, id)?;
    let all = all.into_iter().map(named).collect::<Result<Vec<_>, _>>()?;
    let written = Stages { all, at };
    let any = |stages: &Stages| !stages.all.is_empty();
    let stands = way(ctx, id)?;
    let stands_so_already = stands == Some(written.clone()).filter(any);
    let was_read = stands == over.filter(any);
    match stands_so_already || was_read {
        true => set_stages(ctx, id, written.all, written.at),
        false => Err(stale(format!(
            "{}, which is not what you wrote over: put your change into that and send it with over as Stages answers it now",
            now_standing(id, stands)
        ))),
    }
}

fn now_standing(id: TaskId, stages: Option<Stages>) -> String {
    let Some(Stages { all, at }) = stages else {
        return format!("task {id} has no stages now");
    };
    let named: Vec<String> = (all.iter().enumerate())
        .map(|(place, stage)| format!("{place} {}", stage.name))
        .collect();
    format!(
        "task {id}'s stages are now {} with {at} under way",
        named.join(", ")
    )
}

fn stages_of(ctx: &QueryCtx, id: TaskId) -> Result<Stages, Error> {
    STAGES
        .get(ctx, &id)?
        .ok_or_else(|| wrong_state(format!("task {id} has no stages: WriteStages names them")))
}

pub(crate) fn reach_stage(ctx: &ExecCtx, id: TaskId, at: u32) -> Result<(), Error> {
    let task = stored(ctx, id)?;
    let stages = stages_of(ctx, id)?;
    keep(ctx, &task, Stages { at, ..stages })
}

pub(crate) fn reach_named_stage(
    ctx: &ExecCtx,
    id: TaskId,
    at: u32,
    name: Option<String>,
) -> Result<(), Error> {
    let task = stored(ctx, id)?;
    let stages = stages_of(ctx, id)?;
    let place = usize::try_from(at).unwrap_or(usize::MAX);
    let is_the_one_read = match name {
        Some(name) => (stages.all.get(place)).is_some_and(|stage| stage.name == name.trim()),
        None => stages.all.len() == place,
    };
    match is_the_one_read {
        true => keep(ctx, &task, Stages { at, ..stages }),
        false => Err(stale(format!(
            "{}: name the one you mean by its place in these",
            now_standing(id, Some(stages))
        ))),
    }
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
    let now = naming_mentions(ctx, &parse_message(&task.now))?;
    Ok(Progress {
        title: task.title,
        who: task.owner,
        line: plain_text(&now),
        stages: stages.all,
        at: stages.at,
        running: None,
        over,
        drawn: Later(None),
    })
}

pub(crate) fn look(ctx: &QueryCtx, progress: &Progress) -> Result<Vec<Open<PanelDrawn>>, Error> {
    let owner = progress.who.map(|account| ctx.called(account));
    let owner = owner.transpose()?;
    Ok(store::progress::look(progress, owner.as_deref()))
}
