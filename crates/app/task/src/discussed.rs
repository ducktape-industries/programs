//! What task answers conversations about a task's conversation (it exists, anyone reads it, it
//! closes to posts once the task is finished, its title) and the ops it sends there and to
//! harness: Register, Follow, Retell, the notice that wakes an owner, Covers and CloseBound.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::BorshSerialize;
use conversations::{Access, Address, Hooks, Label, Notice, Posting, Readers, Tags};

use crate::state::TASKS;
use crate::{Happened, Query, Reply, Stamp, TaskId, TaskRow, What};

pub const TASK: &str = "task";
const CONVERSATIONS: &str = conversations::PROGRAM;
const HARNESS: &str = harness::PROGRAM;

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    Hooks {
        discussable: tags(
            &Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            &Reply::Discussable(None),
        ),
        may_post: None,
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub fn resource(task: TaskId) -> conversations::Resource {
    conversations::Resource::new(crate::PROGRAM, TASK, &task.to_string())
}

fn send(ctx: &ExecCtx, target: &str, op: &impl BorshSerialize) {
    ctx.emit(target, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) {
    send(
        ctx,
        CONVERSATIONS,
        &conversations::Op::Register { hooks: hooks() },
    );
}

pub(crate) fn follow(ctx: &ExecCtx, task: TaskId, account: AccountNumber) {
    let op = conversations::Op::Follow {
        resource: resource(task),
        account,
        following: true,
    };
    send(ctx, CONVERSATIONS, &op);
}

pub(crate) fn retell(ctx: &ExecCtx, task: TaskId) {
    let op = conversations::Op::Retell {
        kind: TASK.to_owned(),
        id: task.to_string(),
    };
    send(ctx, CONVERSATIONS, &op);
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn told(what: &What) -> String {
    match what {
        What::Opened(_) => "opened".to_owned(),
        What::Now(now) => format!("NOW: {now}"),
        What::Status(status) => format!("status: {status:?}"),
        What::Owner(Some(owner)) => format!("assigned to {owner}"),
        What::Owner(None) => "unassigned".to_owned(),
        What::Title(title) => format!("renamed: {title}"),
        What::Linked(link) => format!("linked {link}"),
        What::Unlinked(link) => format!("unlinked {link}"),
        What::Note(note) => format!("note: {note}"),
        What::Brief(_) => "brief changed".to_owned(),
        What::Kind { link, kind } if kind.is_empty() => format!("unmarked {link}"),
        What::Kind { link, kind } => format!("marked {link} as {kind}"),
        What::Happened { happened, .. } => match happened {
            Happened::Opened { head } => format!("change opened at {}", short(head)),
            Happened::Pushed { head } => format!("pushed {}", short(head)),
            Happened::Reviewed { verdict } => format!("reviewed: {verdict}"),
            Happened::Merged { commit } => format!("merged as {}", short(commit)),
            Happened::Closed => "change closed".to_owned(),
            Happened::Checked { context, state, .. } => format!("{context}: {state}"),
            Happened::Said { .. } => "new message".to_owned(),
        },
    }
}

pub(crate) fn wake(
    ctx: &ExecCtx,
    task: &TaskRow,
    at: Stamp,
    said_to: &[AccountNumber],
    what: &What,
    about: Option<String>,
) {
    let Some(owner) = task.owner else {
        return;
    };
    let finished = task.status.is_finished();
    let made_by_the_owner = at.by == owner;
    let the_post_already_tells_them = said_to.contains(&owner);
    let stays_asleep = finished || made_by_the_owner || the_post_already_tells_them;
    if stays_asleep {
        return;
    }
    let link = match (about, what) {
        (Some(message), _) => Some(message),
        (None, What::Happened { link, .. }) => link.clone(),
        (None, _) => None,
    };
    let op = conversations::Op::Notify {
        at: Address::of(resource(task.id)),
        message_id: format!("task-{}-step-{}", task.id, task.steps.saturating_sub(1)),
        notice: Notice {
            kind: TASK.to_owned(),
            group: format!("task-{}", task.id),
            subject: task.title.clone(),
            link,
            status: conversations::message::Status::Note,
            detail: told(what),
            concerns: vec![owner],
        },
        by: None,
        text: None,
    };
    send(ctx, CONVERSATIONS, &op);
}

pub(crate) fn cover(
    ctx: &ExecCtx,
    task: TaskId,
    at: &conversations::Resource,
    seq: Option<u64>,
    covered: bool,
) {
    let op = harness::Op::Covers {
        resource: resource(task),
        place: harness::Place::of(Address::of(at.clone()), seq),
        covered,
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn close_bound(ctx: &ExecCtx, task: TaskId) {
    let op = harness::Op::CloseBound {
        resource: resource(task),
    };
    send(ctx, HARNESS, &op);
}

fn task_of(kind: &str, id: &str) -> Option<TaskId> {
    let names_a_task = kind == TASK;
    if !names_a_task {
        return None;
    }
    id.parse().ok()
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    let posting = match row.status.is_finished() {
        true => Posting::Closed,
        false => Posting::Anyone,
    };
    Ok(Some(Access {
        readers: Readers::Anyone,
        group: None,
        posting,
        hears_posts: false,
        moving: false,
    }))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    Ok(Some(Label {
        title: row.title,
        path: vec![task.to_string()],
    }))
}
