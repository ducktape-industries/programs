//! The work other programs have task keep, by the trait `tasks`: opened, linked, held open, handed on
//! and finished as task's own ops do it, and how it stands.
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx};
use tasks_trait::{Over, Stands, Tasks, Work};

use crate::filed::Made;
use crate::program::Task;
use crate::rules::Opening;
use crate::{Op, Query, Status, TaskId};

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
            made: Made::default(),
        };
        crate::rules::open(ctx, opening)
    }

    fn link(ctx: &ExecCtx, task: TaskId, link: String) -> Result<(), Error> {
        Task::execute(ctx, Op::Link { task, link })
    }

    fn keep_open(ctx: &ExecCtx, task: TaskId, until: String) -> Result<(), Error> {
        let until = Some(until);
        Task::execute(ctx, Op::KeepOpen { task, until })
    }

    fn assign(ctx: &ExecCtx, task: TaskId, owner: Option<AccountNumber>) -> Result<(), Error> {
        Task::execute(ctx, Op::Assign { task, owner })
    }

    fn finish(ctx: &ExecCtx, task: TaskId) -> Result<(), Error> {
        let status = Status::Done;
        Task::execute(ctx, Op::SetStatus { task, status })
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
