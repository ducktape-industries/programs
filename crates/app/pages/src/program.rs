//! The program: every op acts as the account the host resolved, and every op and query is handed
//! to its rule.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::rules::{blocks, create_page, edit, page, pages, since};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Pages;

impl Program for Pages {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::CreatePage {
                page,
                place,
                parent,
                title,
            } => create_page(ctx, page, place, parent, title),
            Op::Edit { page, tag, edits } => edit(ctx, page, tag, edits),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Page { page: id } => Reply::Page(page(ctx, id)?),
            Query::Blocks { page, list } => Reply::Blocks(blocks(ctx, page, &list)?),
            Query::Since { page, after, limit } => Reply::Since(since(ctx, page, after, limit)?),
            Query::Placed { place, list } => Reply::Pages(pages(ctx, &place, &list)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Pages);
