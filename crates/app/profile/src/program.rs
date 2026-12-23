//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx, code};

use crate::rules::{clear, entries, named, set};
use crate::{Op, PROGRAM, Query, Reply, kinds};

pub struct Profile;

impl Program for Profile {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[ownership_contract::PROGRAM, "blobs"],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::SetOwners { .. } => Err(Error::new(
                code::UNSUPPORTED,
                "profile refuses SetOwners: the validators' vote names the group that owns the network with ownership's NameOwners",
            )),
            Op::Set { name, value } => set(ctx, name, value),
            Op::Clear { name } => clear(ctx, name),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Entries { names } => Reply::Entries(entries(ctx, names)?),
            Query::Names { page } => Reply::Names(named(ctx, &page)?),
            Query::Owners => Reply::Owners(ownership_contract::network_owners(ctx)?),
            Query::Kinds => Reply::Kinds(
                kinds()
                    .into_iter()
                    .map(|(name, kind)| (name.to_owned(), kind))
                    .collect(),
            ),
        })
    }
}
