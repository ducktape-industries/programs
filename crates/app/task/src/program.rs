//! The program: one match over every op and one over every query, each handed to its rule; at
//! every Set it registers its hooks with conversations and keeps the numbering it has.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::discussed::{discussable, label, register};
use crate::rules::{
    assign, create, first_number, involved, lines, link, link_label, links, newest_steps, note,
    number_from, retitle, river, set_now, set_status, steps, task, tasks, unlink,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Task;

impl Program for Task {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        number_from(ctx, first_number(params)?)?;
        register(ctx);
        Ok(())
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Create {
                title,
                owner,
                requester,
                now,
                links,
            } => create(ctx, title, owner, requester, now, links).map(|_| ()),
            Op::SetNow { task, now } => set_now(ctx, task, now),
            Op::SetStatus { task, status } => set_status(ctx, task, status),
            Op::Assign { task, owner } => assign(ctx, task, owner),
            Op::Retitle { task, title } => retitle(ctx, task, title),
            Op::Link { task, link: to } => link(ctx, task, to),
            Op::Unlink { task, link } => unlink(ctx, task, link),
            Op::Note { task, text } => note(ctx, task, text),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Task { task: id } => Reply::Task(task(ctx, id)?),
            Query::Tasks { status, page } => Reply::Tasks(tasks(ctx, status, &page)?),
            Query::Links { task, page } => Reply::Links(links(ctx, task, &page)?),
            Query::Steps { task, page } => Reply::Steps(steps(ctx, task, &page)?),
            Query::River { page } => Reply::Tasks(river(ctx, &page)?),
            Query::Lines { page } => Reply::Lines(lines(ctx, &page)?),
            Query::LinkPreviews(ask) => Reply::LinkPreviews(::store::labels::answer(
                ctx,
                ask,
                |path| link_label(ctx, path),
            )?),
            Query::Discussable { kind, id } => Reply::Discussable(discussable(ctx, &kind, &id)?),
            Query::Label { kind, id } => Reply::Label(label(ctx, &kind, &id)?),
            Query::Involved { account, page } => Reply::Tasks(involved(ctx, account, &page)?),
            Query::NewestSteps { task, page } => Reply::Steps(newest_steps(ctx, task, &page)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Task);
