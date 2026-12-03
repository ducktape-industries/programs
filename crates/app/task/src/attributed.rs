//! What task tells attribution about each task: its owner (an assignment) and its requester
//! while it is open, both withdrawn once it finishes, so each reaches that account's inbox.
use ::program::{Error, ExecCtx, QueryCtx, Reply, invalid, unexpected_reply};
use attribution::{Actor, Object, Reason, Relation, Source, Update};

use crate::rules::stored;
use crate::state::{BY_STATUS, REPORTING};
use crate::{PageRequest, Status, TASK, TaskRow};

pub const REQUESTER: &str = "requester";

const OPEN: [Status; 3] = [Status::Todo, Status::Active, Status::Waiting];

pub fn relations(task: &TaskRow) -> Vec<Relation> {
    if task.status.is_finished() {
        return Vec::new();
    }
    let related = |recipient, reason| Relation {
        recipient,
        reason,
        detail: Vec::new(),
    };
    let owner = task.owner.map(|owner| related(owner, Reason::Assignment));
    let requester = (task.requester)
        .map(|requester| related(requester, Reason::Defined(REQUESTER.into())));
    owner.into_iter().chain(requester).collect()
}

fn object(task: &TaskRow) -> Object {
    Object {
        kind: TASK.into(),
        id: task.id.to_string(),
    }
}

fn update(task: &TaskRow, actor: Actor) -> Update {
    Update {
        object: object(task),
        revision: u64::from(task.steps),
        actor,
        relations: relations(task),
        transfers: Vec::new(),
    }
}

pub(crate) fn report(ctx: &ExecCtx, task: &TaskRow) {
    let op = attribution::Op::Attribute(update(task, Actor::Account(task.updated.by)));
    ctx.emit(attribution::PROGRAM, &op, Reply::None);
}

fn unreported(ctx: &QueryCtx, task: &TaskRow) -> Result<bool, Error> {
    let source = Source {
        program: ctx.env().program.clone(),
        object: object(task),
    };
    let asked = attribution::Query::Relations { source };
    match ctx.query(attribution::PROGRAM, &asked)? {
        attribution::Reply::Relations(held) => Ok(held.is_none()),
        other => Err(unexpected_reply(attribution::PROGRAM, "Relations", &other)),
    }
}

pub(crate) fn index(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("an index walk reads at least one task"));
    }
    let (tag, after) = REPORTING
        .get(ctx)?
        .flatten()
        .unwrap_or((Status::Todo.tag(), None));
    let page = PageRequest {
        after,
        limit: Some(u64::from(limit)),
    };
    let listed = BY_STATUS.range_of(ctx, &tag, &page)?;
    let mut updates = Vec::new();
    for (_, id) in listed.items {
        let task = stored(ctx, id)?;
        if !relations(&task).is_empty() && unreported(ctx, &task)? {
            updates.push(update(&task, Actor::Program(ctx.env().program.clone())));
        }
    }
    if !updates.is_empty() {
        let op = attribution::Op::AttributeBatch { updates };
        ctx.emit(attribution::PROGRAM, &op, Reply::None);
    }
    let mut open = OPEN.iter().map(|status| status.tag());
    let following = open.find(|open| *open == tag).and(open.next());
    let walk = match (listed.next, following) {
        (Some(next), _) => Some((tag, Some(next))),
        (None, Some(status)) => Some((status, None)),
        (None, None) => None,
    };
    let ended = walk.is_none();
    REPORTING.put(ctx, &walk);
    ctx.set_return_data(abi::encode(&ended));
    Ok(ended)
}
