//! The program: every op and every query, each handed to its rule with every program it names read
//! as the id that program runs under now.

use ::program::{Error, ExecCtx, Need, Party, Program, QueryCtx, Resource};
use abi::{carrier, kernel};
use programs_contract::renames::{ReadRenames as _, Renames};

use crate::reads::{readable, readers, set_readers};
use crate::rules::{
    check, index, judged, list, lists, migrate, moved, resource_of, set, writers_of,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Access;

fn now(ctx: &QueryCtx) -> Result<Renames, Error> {
    ctx.renames(ctx.env().height)
}

impl Program for Access {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::rules::init(ctx)
    }

    fn upgraded(ctx: &ExecCtx, _from: ::program::BlobId) -> Result<(), Error> {
        crate::upgrade::carry_on(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Set { program, key, list } => {
                let now = now(ctx)?;
                let list = list.map(|list| now.ownership(&list));
                set(ctx, now.id(&program), key, list)
            }
            Op::Move { program, from, to } => moved(ctx, now(ctx)?.id(&program), &from, &to),
            Op::Migrate {
                height,
                first,
                last,
            } => migrate(ctx, height, first, last),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Index { limit } => index(ctx, limit),
            Op::SetReaders { program, policy } => set_readers(ctx, now(ctx)?.id(&program), policy),
        }
    }

    fn access(_: &QueryCtx, _: &Op) -> Result<Vec<Need>, Error> {
        Ok(Vec::new())
    }

    fn resource(_: &QueryCtx, _: &str) -> Result<Resource, Error> {
        Ok(Resource::default())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::rules::renamed(ctx, from, to)?;
        crate::reads::renamed(ctx, from, to)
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
            Query::List { program, key } => Reply::List(list(ctx, &now(ctx)?.id(&program), &key)?),
            Query::Resource { program, key } => {
                Reply::Resource(resource_of(ctx, &now(ctx)?.id(&program), &key)?)
            }
            Query::Writers { program, key } => {
                Reply::Writers(writers_of(ctx, &now(ctx)?.id(&program), &key)?)
            }
            Query::Lists { program, page } => {
                Reply::Lists(lists(ctx, &now(ctx)?.id(&program), &page)?)
            }
            Query::Readable { reader } => Reply::Readable(readable(ctx, &reader)?),
            Query::Readers { page } => Reply::Readers(readers(ctx, &page)?),
            Query::Judge {
                program,
                actor,
                needs,
            } => {
                let now = now(ctx)?;
                let actor: Vec<Party> = actor.iter().map(|party| now.party(party)).collect();
                Reply::Judged(judged(ctx, &now.id(&program), &actor, &needs)?)
            }
        })
    }
}
