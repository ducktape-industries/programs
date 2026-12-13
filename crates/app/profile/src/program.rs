//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::rules::{clear, entries, named, owners, set, set_owners};
use crate::{Op, PROGRAM, Query, Reply, kinds};

pub struct Profile;

impl Program for Profile {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::SetOwners { group } => set_owners(ctx, group),
            Op::Set { name, value } => set(ctx, name, value),
            Op::Clear { name } => clear(ctx, name),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Entries { names } => Reply::Entries(entries(ctx, names)?),
            Query::Names { page } => Reply::Names(named(ctx, &page)?),
            Query::Owners => Reply::Owners(owners(ctx)?),
            Query::Kinds => Reply::Kinds(
                kinds()
                    .into_iter()
                    .map(|(name, kind)| (name.to_owned(), kind))
                    .collect(),
            ),
        })
    }
}
