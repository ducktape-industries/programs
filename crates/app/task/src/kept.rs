//! Tasks kept in a Personal Workspace: the one boundary every op and query of task passes, so a
//! task the program filling the hierarchy role keeps for an account is read and changed by that
//! account alone; and whether a task is one account's alone.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use hierarchy::keeping;

use crate::state::{PARTICIPANTS, TASKS};
use crate::{Op, Query, Reply, TaskId, rules};

fn address(ctx: &QueryCtx, task: TaskId) -> String {
    let number = task.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()]).unwrap_or_default()
}

pub(crate) fn keeper(ctx: &QueryCtx, task: TaskId) -> Result<Option<AccountNumber>, Error> {
    keeping::keeper(ctx, &address(ctx, task))
}

pub(crate) fn shown(ctx: &QueryCtx, task: TaskId) -> Result<bool, Error> {
    keeping::is_shown(ctx, &address(ctx, task))
}

pub(crate) fn query_reads(ctx: &QueryCtx, query: &Query) -> Result<(), Error> {
    let task = match query {
        Query::Task { task }
        | Query::Brief { task }
        | Query::Links { task, .. }
        | Query::Steps { task, .. }
        | Query::NewestSteps { task, .. }
        | Query::LinkStamps { task, .. }
        | Query::Participants { task, .. }
        | Query::LinkKinds { task, .. }
        | Query::KindedLinks { task, .. }
        | Query::KindedLinksOf { task, .. } => *task,
        Query::Tasks { .. }
        | Query::River { .. }
        | Query::Lines { .. }
        | Query::Involved { .. }
        | Query::NewestInStatus { .. }
        | Query::Numbered { .. }
        | Query::Counts => return Ok(()),
        Query::LinkPreviews(_) | Query::Label { .. } => return Ok(()),
        Query::Discussable { .. }
        | Query::MayPost { .. }
        | Query::Hearing { .. }
        | Query::Alone { .. } => return Ok(()),
    };
    keeping::reads(ctx, &address(ctx, task))
}

pub(crate) fn reply_shown(ctx: &QueryCtx, reply: Reply) -> Result<Reply, Error> {
    let at = |task: TaskId| address(ctx, task);
    Ok(match reply {
        Reply::Tasks(listed) => Reply::Tasks(keeping::only_shown(ctx, listed, |row| at(row.id))?),
        Reply::Lines(lines) => Reply::Lines(keeping::only_shown(ctx, lines, |line| at(line.id))?),
        other => other,
    })
}

pub(crate) fn link_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let named = path.first().and_then(|task| task.parse::<TaskId>().ok());
    if let Some(task) = named {
        let is_shown = shown(ctx, task)?;
        if !is_shown {
            return Ok(None);
        }
    }
    rules::link_label(ctx, path)
}

pub(crate) fn op_writes(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let task = match op {
        Op::SetNow { task, .. }
        | Op::SetStatus { task, .. }
        | Op::Assign { task, .. }
        | Op::Retitle { task, .. }
        | Op::Link { task, .. }
        | Op::Unlink { task, .. }
        | Op::Note { task, .. }
        | Op::SetBrief { task, .. }
        | Op::SetLinkKind { task, .. }
        | Op::Hand { task, .. } => *task,
        Op::Create { .. }
        | Op::Open { .. }
        | Op::OpenUnder { .. }
        | Op::Forged(_)
        | Op::Posted(_)
        | Op::Hear { .. }
        | Op::Index { .. }
        | Op::FileByStatus { .. }
        | Op::SetThreads { .. }
        | Op::WithdrawPostNotices { .. }
        | Op::RegisterExisting { .. }
        | Op::Kept { .. } => return Ok(()),
    };
    keeping::changes(ctx, &address(ctx, task))
}

pub(crate) fn keep(ctx: &ExecCtx) {
    let alone = Query::Alone {
        rest: String::new(),
        account: 0,
    };
    let kept = Op::Kept {
        rest: String::new(),
    };
    keeping::keep(ctx, &alone, &Reply::Alone(false), &kept);
}

pub(crate) fn kept(ctx: &ExecCtx, rest: &str) -> Result<(), Error> {
    keeping::told_by_the_workspace(ctx)?;
    if let Ok(task) = rest.parse::<TaskId>() {
        crate::discussed::retell(ctx, task);
    }
    Ok(())
}

pub(crate) fn alone(ctx: &QueryCtx, rest: &str, account: AccountNumber) -> Result<bool, Error> {
    let Ok(task) = rest.parse::<TaskId>() else {
        return Ok(false);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(false);
    };
    let owns_it = row.owner == Some(account);
    let asked_for_it = row.requester == Some(account);
    if !(owns_it & asked_for_it) {
        return Ok(false);
    }
    let changers = PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&task).limit(2))?;
    Ok(changers.iter().all(|(_, changer)| *changer == account))
}
