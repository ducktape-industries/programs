//! The work other programs have task keep, by the trait `tasks`: opened, linked, held open, handed on
//! and finished as task's own ops do it, and how it stands.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx};
use tasks_trait::{Over, Stands, Tasks, Work};

use crate::program::Task;
use crate::rules::Opening;
use crate::{Op, Query, Status, TaskId};

fn own(asked: tasks_trait::Op) -> Op {
    use tasks_trait::Op as Asked;
    match asked {
        Asked::Open(work) => Op::Open {
            title: work.title,
            owner: work.owner,
            requester: None,
            now: String::new(),
            links: work.links,
            brief: work.brief,
        },
        Asked::Link {
            task,
            link,
            until_over: false,
        } => Op::Link { task, link },
        Asked::Link {
            task,
            link,
            until_over: true,
        } => Op::KeepOpen {
            task,
            until: Some(link),
        },
        Asked::Assign { task, owner } => Op::Assign { task, owner },
        Asked::Finish { task } => Op::SetStatus {
            task,
            status: Status::Done,
        },
    }
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    let asked = Called::opened::<tasks_trait::Op, tasks_trait::Op>(op)?;
    Some(crate::describe(&own(asked)))
}

impl Tasks for Task {
    fn open(ctx: &ExecCtx, work: Work) -> Result<TaskId, Error> {
        let Work {
            title,
            brief,
            links,
            owner,
        } = work;
        let opening = Opening {
            title,
            owner,
            requester: None,
            now: String::new(),
            links,
            brief,
            parent: None,
            size: None,
        };
        crate::rules::open(ctx, opening)
    }

    fn link(ctx: &ExecCtx, task: TaskId, link: String, until_over: bool) -> Result<(), Error> {
        let asked = tasks_trait::Op::Link {
            task,
            link,
            until_over,
        };
        Task::execute(ctx, own(asked))
    }

    fn assign(ctx: &ExecCtx, task: TaskId, owner: Option<AccountNumber>) -> Result<(), Error> {
        Task::execute(ctx, own(tasks_trait::Op::Assign { task, owner }))
    }

    fn finish(ctx: &ExecCtx, task: TaskId) -> Result<(), Error> {
        Task::execute(ctx, own(tasks_trait::Op::Finish { task }))
    }

    fn stands(ctx: &QueryCtx, task: TaskId) -> Result<Option<Stands>, Error> {
        crate::kept::query_reads(ctx, &Query::Task { task })?;
        let row = crate::rules::task(ctx, task)?;
        Ok(row.map(|row| Stands {
            owner: row.owner,
            over: match row.status {
                Status::Todo | Status::Active | Status::Waiting => None,
                Status::Done => Some(Over::Done),
                Status::Cancelled => Some(Over::Dropped),
            },
        }))
    }
}
