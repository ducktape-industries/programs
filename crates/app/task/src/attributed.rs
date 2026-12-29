//! What task tells the notifications role about each task: its owner (an assignment) and its
//! requester while it is open, both withdrawn once it finishes. Every one is told quietly: kept in
//! the record and told nowhere, so only an explicit tag notifies the person.
use ::program::{Error, ExecCtx};
use notifications_trait::{Relation, Report, Strength};
use notifier_trait::{Actor, Object, Reason};

use crate::rules::{newest_first, stored};
use crate::state::NEWEST_BY_STATUS;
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
    let requester =
        (task.requester).map(|requester| related(requester, Reason::Defined(REQUESTER.into())));
    owner.into_iter().chain(requester).collect()
}

fn object(task: &TaskRow) -> Result<Object, Error> {
    Object::new(TASK, task.id.to_string())
}

fn report_of(task: &TaskRow, actor: Actor) -> Result<Report, Error> {
    let made = Strength::of_act_by(&actor, false);
    let told = relations(task).into_iter();
    Ok(Report {
        object: object(task)?,
        actor,
        relations: told.map(|related| related.noted(Some(made))).collect(),
    })
}

pub(crate) fn report(ctx: &ExecCtx, task: &TaskRow) -> Result<(), Error> {
    let actor = Actor::Account(task.updated.by);
    notifications_trait::report(ctx, vec![report_of(task, actor)?]);
    Ok(())
}

pub(crate) type Reporting = (u8, Option<Vec<u8>>);

pub(crate) fn report_a_page(
    ctx: &ExecCtx,
    from: Option<Reporting>,
    limit: Option<u64>,
) -> Result<Option<Reporting>, Error> {
    if notifications_trait::seated(ctx).is_none() {
        return Ok(None);
    }
    let (tag, after) = from.unwrap_or((Status::Todo.tag(), None));
    let page = PageRequest { after, limit };
    let listed = NEWEST_BY_STATUS.range_of(ctx, &tag, &page)?;
    let mut reports = Vec::new();
    for (_, inverted) in listed.items {
        let task = stored(ctx, newest_first(inverted))?;
        if !relations(&task).is_empty() {
            let actor = Actor::Program(ctx.env().program.clone());
            reports.push(report_of(&task, actor)?);
        }
    }
    if !reports.is_empty() {
        notifications_trait::report(ctx, reports);
    }
    let mut open = OPEN.iter().map(|status| status.tag());
    let following = open.find(|open| *open == tag).and(open.next());
    Ok(match (listed.next, following) {
        (Some(next), _) => Some((tag, Some(next))),
        (None, Some(status)) => Some((status, None)),
        (None, None) => None,
    })
}
