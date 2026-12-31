//! The program: every op and every query, each handed to its rule with every program it names read
//! as the id that program runs under now.

use ::program::{Error, ExecCtx, Need, Ownership, Party, Program, QueryCtx, Resource};
use abi::{carrier, kernel};

use crate::reads::{readable, readers, renamed, set_readers};
use crate::rules::{
    amend, check, in_force, judged, judged_own, list, lists, moved, resource_of, set, writers_of,
};
use crate::{Letting, Op, PROGRAM, Query, Reply};

pub struct Access;

impl Program for Access {
    const NAME: &'static str = PROGRAM;
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Access: followed_trait));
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

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::SetList {
                program,
                key,
                to: Letting::Whole(list),
            }
            | Op::Set { program, key, list } => {
                in_force(ctx, &program, &key)?;
                let list = list.map(|list| ctx.ownership_runs_as(list)).transpose()?;
                set(ctx, ctx.runs_as(&program)?, key, list)
            }
            Op::SetList {
                program,
                key,
                to: Letting::Amended { add, remove },
            }
            | Op::Amend {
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
            Op::CarryOn => crate::upgrade::carry_on(ctx),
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
                let (program, actor) = (ctx.runs_as(&program)?, now(ctx, actor)?);
                let resource = |at: &str| resource_of(ctx, &program, at);
                Reply::Judged(judged(ctx, &program, &actor, &needs, resource)?)
            }
            Query::JudgeOwn { actor, needs, kept } => {
                Reply::Judged(judged_own(ctx, &now(ctx, actor)?, &needs, &kept)?)
            }
        })
    }
}

fn now(ctx: &QueryCtx, actor: Vec<Party>) -> Result<Vec<Party>, Error> {
    let now = actor.into_iter().map(|party| ctx.party_runs_as(party));
    now.collect()
}
