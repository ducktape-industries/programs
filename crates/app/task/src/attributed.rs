//! What task tells the notifications role about each task: its owner (an assignment) and its
//! requester while it is open, both withdrawn once it finishes. Every one is told quietly: kept in
//! the record and told nowhere, so only an explicit tag notifies the person.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, invalid, unexpected_reply};
use notifications_contract::{Actor, Object, Reason, Relation, Report, Source, Strength};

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
        revision: u64::from(task.steps),
        actor,
        relations: told.map(|related| related.noted(Some(made))).collect(),
        transfers: Vec::new(),
    })
}

pub(crate) fn report(ctx: &ExecCtx, task: &TaskRow) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let actor = Actor::Account(task.updated.by);
    let op = notifications_contract::Op::Report(report_of(task, actor)?);
    ctx.emit(&seat, &op, Reply::None);
    Ok(())
}

fn unreported(ctx: &QueryCtx, seat: &ProgramId, task: &TaskRow) -> Result<bool, Error> {
    let source = Source {
        program: ctx.env().program.clone(),
        object: object(task)?,
    };
    let asked = notifications_contract::Query::Relations { source };
    match ctx.query(seat, &asked)? {
        notifications_contract::Reply::Relations(held) => Ok(held.is_none()),
        other => Err(unexpected_reply(seat, "Relations", &other)),
    }
}

pub(crate) fn index(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("an index walk reads at least one task"));
    }
    let walk = report_a_page(ctx, REPORTING.get(ctx)?.flatten(), Some(u64::from(limit)))?;
    let ended = walk.is_none();
    REPORTING.put(ctx, &walk);
    ctx.set_return_data(abi::encode(&ended));
    Ok(ended)
}

pub(crate) type Reporting = (u8, Option<Vec<u8>>);

pub(crate) fn report_a_page(
    ctx: &ExecCtx,
    from: Option<Reporting>,
    limit: Option<u64>,
) -> Result<Option<Reporting>, Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(None);
    };
    let (tag, after) = from.unwrap_or((Status::Todo.tag(), None));
    let page = PageRequest { after, limit };
    let listed = BY_STATUS.range_of(ctx, &tag, &page)?;
    let mut reports = Vec::new();
    for (_, id) in listed.items {
        let task = stored(ctx, id)?;
        if !relations(&task).is_empty() && unreported(ctx, &seat, &task)? {
            let actor = Actor::Program(ctx.env().program.clone());
            reports.push(report_of(&task, actor)?);
        }
    }
    if !reports.is_empty() {
        let op = notifications_contract::Op::ReportBatch { reports };
        ctx.emit(&seat, &op, Reply::None);
    }
    let mut open = OPEN.iter().map(|status| status.tag());
    let following = open.find(|open| *open == tag).and(open.next());
    Ok(match (listed.next, following) {
        (Some(next), _) => Some((tag, Some(next))),
        (None, Some(status)) => Some((status, None)),
        (None, None) => None,
    })
}
