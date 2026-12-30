//! The program: its ops and its queries, each handed to its rule.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::rules::{scheduled, whole, whole_now};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Updates;

impl Program for Updates {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Updates: software_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = &[];

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Whole { changes } => whole(ctx, changes),
            Op::WholeNow { changes, passes } => whole_now(ctx, &changes, passes),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Scheduled { changes } => Reply::Scheduled(scheduled(ctx, changes)?),
            Query::LinksFound(ask) => {
                let found = |typed: &str, page| crate::offers::links(ctx, typed, &page);
                Reply::LinksFound(::store::found::answer(ctx, ask, found)?)
            }
            Query::Offered { page } => Reply::Offered(crate::offers::offered(ctx, &page)?),
        })
    }
}
