//! Tasks kept in a Personal Workspace: the one boundary every op and query of task passes, so a
//! task the program filling the hierarchy role keeps for an account is read and changed by that
//! account alone; and whether a task is one account's alone.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use hierarchy_contract::keeping;
use store::progress::Progress;
use store::said::{LinkSaid, Said};
use store::standings::Standing;

use crate::state::{KEEPERS, PARTICIPANTS, TASKS};
use crate::{Op, PageResponse, Query, Reply, TaskId, TaskRow, rules};

pub(crate) fn readers(ctx: &QueryCtx, task: TaskId) -> Result<Option<Vec<AccountNumber>>, Error> {
    Ok(KEEPERS.of(ctx, task.into())?.readers())
}

pub(crate) fn shown(ctx: &QueryCtx, task: TaskId) -> Result<bool, Error> {
    KEEPERS.is_shown(ctx, task.into())
}

pub(crate) fn those_shown(ctx: &QueryCtx, tasks: Vec<TaskId>) -> Result<Vec<TaskId>, Error> {
    KEEPERS.only_shown_rows(ctx, tasks, |task| (*task).into())
}

pub(crate) fn asked_by_its_conversation(ctx: &QueryCtx, task: TaskId) -> Result<bool, Error> {
    match ctx.sent_by_program(conversations_contract::PROGRAM)? {
        true => Ok(true),
        false => shown(ctx, task),
    }
}

pub(crate) fn query_reads(ctx: &QueryCtx, query: &Query) -> Result<(), Error> {
    let task = match query {
        Query::Task { task }
        | Query::Brief { task }
        | Query::Steps { task, .. }
        | Query::NewestSteps { task, .. }
        | Query::LinkStamps { task, .. }
        | Query::Participants { task, .. }
        | Query::KindedLinks { task, .. }
        | Query::KindedLinksOf { task, .. }
        | Query::Stages { task } => *task,
        Query::River { .. }
        | Query::Candidates { .. }
        | Query::Involved { .. }
        | Query::Finished { .. }
        | Query::NewestInStatus { .. }
        | Query::Numbered { .. }
        | Query::Waits { .. }
        | Query::Recommendations { .. }
        | Query::KeptOpen { .. }
        | Query::Holds { .. }
        | Query::AwaitedBy { .. }
        | Query::ParticipantsOf { .. }
        | Query::Linking { .. }
        | Query::FinishedBetween { .. }
        | Query::Search { .. }
        | Query::Counts => return Ok(()),
        Query::LinkPreviews(_)
        | Query::LinkStandings(_)
        | Query::LinkProgress(_)
        | Query::LinkGlances(_)
        | Query::LinkEnds(_)
        | Query::LinksFound(_)
        | Query::LinkSaid(_)
        | Query::Label { .. }
        | Query::Link { .. } => return Ok(()),
        Query::Discussable { .. }
        | Query::MayPost { .. }
        | Query::Hearing { .. }
        | Query::Panels(_)
        | Query::Asks(_)
        | Query::Alone { .. } => return Ok(()),
    };
    KEEPERS.reads(ctx, task.into())
}

pub(crate) fn reply_shown(ctx: &QueryCtx, reply: Reply) -> Result<Reply, Error> {
    Ok(match reply {
        Reply::Tasks(listed) => Reply::Tasks(shown_of(ctx, listed)?),
        Reply::Waits(waits) => {
            Reply::Waits(KEEPERS.only_shown(ctx, waits, |(task, _)| (*task).into())?)
        }
        Reply::Recommendations(told) => {
            Reply::Recommendations(KEEPERS.only_shown(ctx, told, |(task, _)| (*task).into())?)
        }
        Reply::KeptOpen(kept) => {
            Reply::KeptOpen(KEEPERS.only_shown(ctx, kept, |(task, _)| (*task).into())?)
        }
        Reply::Holds(held) => {
            Reply::Holds(KEEPERS.only_shown(ctx, held, |(task, _)| (*task).into())?)
        }
        Reply::AccountsOf(people) => {
            Reply::AccountsOf(KEEPERS.only_shown(ctx, people, |(task, _)| (*task).into())?)
        }
        Reply::FinishedAt(finished) => {
            Reply::FinishedAt(KEEPERS.only_shown(ctx, finished, |(task, ..)| (*task).into())?)
        }
        other => other,
    })
}

pub(crate) fn shown_of(
    ctx: &QueryCtx,
    listed: PageResponse<TaskRow>,
) -> Result<PageResponse<TaskRow>, Error> {
    KEEPERS.only_shown(ctx, listed, |row| row.id.into())
}

pub(crate) fn link_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some(seq) = crate::discussed::link(path).and_then(|named| named.seq) else {
        return Ok(linked(ctx, path)?.map(|task| task.title));
    };
    let Some(task) = linked(ctx, &path[..1])? else {
        return Ok(None);
    };
    let talk = task_contract::resource(task.id);
    conversations_contract::linked_message_label(ctx, &task.title, talk, seq)
}

pub(crate) fn link_standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    (linked(ctx, path)?)
        .map(|task| rules::standing(ctx, task))
        .transpose()
}

pub(crate) fn link_progress(ctx: &QueryCtx, path: &[String]) -> Result<Option<Progress>, Error> {
    (linked(ctx, path)?)
        .map(|task| crate::stages::progress(ctx, task))
        .transpose()
}

pub(crate) fn link_said(ctx: &QueryCtx, ask: &LinkSaid) -> Result<Said, Error> {
    match linked(ctx, &ask.path)? {
        Some(task) => crate::nows::said(ctx, task.id, &ask.page),
        None => Ok(PageResponse {
            height: ctx.env().height,
            items: Vec::new(),
            next: None,
        }),
    }
}

fn linked(ctx: &QueryCtx, path: &[String]) -> Result<Option<TaskRow>, Error> {
    let [number] = path else {
        return Ok(None);
    };
    let Ok(task) = number.parse::<TaskId>() else {
        return Ok(None);
    };
    match shown(ctx, task)? {
        true => TASKS.get(ctx, &task),
        false => Ok(None),
    }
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
        | Op::WriteBrief { task, .. }
        | Op::SetLinkKind { task, .. }
        | Op::Hand { task, .. }
        | Op::Await { task, .. }
        | Op::AwaitAlso { task, .. }
        | Op::Recommend { task, .. }
        | Op::Answer { task, .. }
        | Op::KeepOpen { task, .. }
        | Op::Hold { task, .. }
        | Op::Clear { task, .. }
        | Op::SetStages { task, .. }
        | Op::WriteStages { task, .. }
        | Op::ReachStage { task, .. }
        | Op::ReachNamedStage { task, .. } => *task,
        Op::Open { .. }
        | Op::OpenUnder { .. }
        | Op::SetThreads { .. }
        | Op::Kept { .. }
        | Op::Announced(_)
        | Op::CarryOn => return Ok(()),
    };
    KEEPERS.changes(ctx, task.into())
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
    let told = KEEPERS.told(ctx, rest)?;
    if let Some(task) = told.and_then(|task| TaskId::try_from(task).ok()) {
        crate::discussed::retell(ctx, task);
        if let Some(row) = TASKS.get(ctx, &task)? {
            crate::heard::announce_moved(ctx, &row)?;
            crate::heard::announce_asked(ctx, &row)?;
        }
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
    let is_answered = keeping::asked_by_the_workspace(ctx)? || shown(ctx, task)?;
    if !is_answered {
        return Ok(false);
    }
    let owns_it = row.owner == Some(account);
    let asked_for_it = row.requester == Some(account);
    if !(owns_it & asked_for_it) {
        return Ok(false);
    }
    let changers = PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&task).limit(2))?;
    Ok(changers.iter().all(|(_, changer)| *changer == account))
}
