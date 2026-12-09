//! The program: every op and every query, each handed to its rule.

use ::program::{Error, ExecCtx, Need, Program, QueryCtx, Resource};
use abi::{carrier, kernel};

use crate::reads::{readable, readers, set_readers};
use crate::rules::{
    check, index, judged, list, lists, migrate, moved, resource_of, set, writers_of,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Access;

impl Program for Access {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        crate::rules::init(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Set { program, key, list } => set(ctx, program, key, list),
            Op::Move { program, from, to } => moved(ctx, program, &from, &to),
            Op::Migrate {
                height,
                first,
                last,
            } => migrate(ctx, height, first, last),
            Op::Index { limit } => index(ctx, limit),
            Op::SetReaders { program, policy } => set_readers(ctx, program, policy),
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
            Query::List { program, key } => Reply::List(list(ctx, &program, &key)?),
            Query::Resource { program, key } => Reply::Resource(resource_of(ctx, &program, &key)?),
            Query::Writers { program, key } => Reply::Writers(writers_of(ctx, &program, &key)?),
            Query::Lists { program, page } => Reply::Lists(lists(ctx, &program, &page)?),
            Query::Readable { reader } => Reply::Readable(readable(ctx, &reader)?),
            Query::Readers { page } => Reply::Readers(readers(ctx, &page)?),
            Query::Judge {
                program,
                actor,
                needs,
            } => Reply::Judged(judged(ctx, &program, &actor, &needs)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Access);
