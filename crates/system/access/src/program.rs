//! The program: every op and every query, each handed to its rule with every program it names read
//! as the id that program runs under now.

use ::program::{Error, ExecCtx, Need, Ownership, Party, Program, QueryCtx, Resource};
use abi::{carrier, kernel};

use crate::reads::{readable, readers, renamed, set_readers};
use crate::rules::{
    amend, check, in_force, judged, list, lists, moved, resource_of, set, writers_of,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Access;

impl Program for Access {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(ctx: &ExecCtx, from: ::program::BlobId) -> Result<(), Error> {
        moves::upgraded(ctx, crate::upgrade::MOVES, from);
        crate::upgrade::carry_on(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Set { program, key, list } => {
                in_force(ctx, &program, &key)?;
                let list = list.map(|list| ctx.ownership_runs_as(list)).transpose()?;
                set(ctx, ctx.runs_as(&program)?, key, list)
            }
            Op::Amend {
                program,
                key,
                add,
                remove,
            } => {
                in_force(ctx, &program, &key)?;
                let now = |parties| ctx.ownership_runs_as(Ownership::Listed(parties));
                amend(ctx, ctx.runs_as(&program)?, key, &now(add)?, &now(remove)?)
            }
            Op::Move { program, from, to } => moved(ctx, ctx.runs_as(&program)?, &from, &to),
            Op::Migrate { .. } => store::Renamed::migrate(),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Index { .. } => store::Renamed::index(ctx),
            Op::SetReaders { program, policy } => set_readers(ctx, ctx.runs_as(&program)?, policy),
        }
    }

    fn access(_: &QueryCtx, _: &Op) -> Result<Vec<Need>, Error> {
        Ok(Vec::new())
    }

    fn resource(_: &QueryCtx, _: &str) -> Result<Resource, Error> {
        Ok(Resource::default())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        renamed(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Access(kernel::access::Ask::Check {
                program,
                actor,
                needs,
            }) => check(ctx, program, actor, needs),
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        match read {
            carrier::Read::Access(carrier::access::Read::Readable { reader }) => Ok(
                carrier::Answer::Access(carrier::access::Answer::Readable(readable(ctx, &reader)?)),
            ),
            other => Err(::program::carrier_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::List { program, key } => {
                in_force(ctx, &program, &key)?;
                Reply::List(list(ctx, &ctx.runs_as(&program)?, &key)?)
            }
            Query::Resource { program, key } => {
                Reply::Resource(resource_of(ctx, &ctx.runs_as(&program)?, &key)?)
            }
            Query::Writers { program, key } => {
                in_force(ctx, &program, &key)?;
                Reply::Writers(writers_of(ctx, &ctx.runs_as(&program)?, &key)?)
            }
            Query::Lists { program, page } => {
                Reply::Lists(lists(ctx, &ctx.runs_as(&program)?, &page)?)
            }
            Query::Readable { reader } => Reply::Readable(readable(ctx, &reader)?),
            Query::Readers { page } => Reply::Readers(readers(ctx, &page)?),
            Query::Judge {
                program,
                actor,
                needs,
            } => {
                for need in &needs {
                    in_force(ctx, &program, &need.key)?;
                }
                let actor = actor.into_iter().map(|party| ctx.party_runs_as(party));
                let actor = actor.collect::<Result<Vec<Party>, _>>()?;
                Reply::Judged(judged(ctx, &ctx.runs_as(&program)?, &actor, &needs)?)
            }
        })
    }
}
