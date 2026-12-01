//! What task answers conversations about a task's conversation (it exists, anyone reads it, it
//! closes to posts once the task is finished, its title) and the ops it sends there and to
//! harness: Register, Follow, Retell, and CloseBound as a task finishes.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::BorshSerialize;
use conversations::{Access, Hooks, Label, Posting, Readers, Tags};

use crate::state::TASKS;
use crate::{Query, Reply, TaskId};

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
    send(ctx, CONVERSATIONS, &conversations::Op::Register { hooks: hooks() });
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
