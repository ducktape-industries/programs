//! The programs role as native tests read it: `Renamer` answers the renames its op sets and each
//! program rostered at `ROSTERED` under the id they leave it, and
//! `Rostered` answers every program rostered at `ROSTERED`, with no renames.
use program::{Error, ExecCtx, Program, ProgramId, QueryCtx, code};

use crate::{Entry, Query, Reply};

pub struct Renamer;

const RENAMES: &[u8] = b"renames";

impl Program for Renamer {
    const NAME: &'static str = "programs";
    type Op = Vec<(ProgramId, ProgramId)>;
    type Query = Query;
    type Reply = Reply;

    fn execute(ctx: &ExecCtx, renames: Vec<(ProgramId, ProgramId)>) -> Result<(), Error> {
        ctx.set(RENAMES, abi::encode(&renames));
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let renames: Vec<(ProgramId, ProgramId)> = match ctx.get(RENAMES) {
            Some(bytes) => abi::decode(&bytes).map_err(program::kernel::error_from)?,
            None => Vec::new(),
        };
        match query {
            Query::Renames(_) => Ok(Reply::Renames(renames)),
            Query::Program(asked) => {
                let now = renames.iter().fold(asked, |id, (from, to)| {
                    let moved = *from == id;
                    if moved { to.clone() } else { id }
                });
                Ok(rostered(ctx, now))
            }
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's programs role answers only Program and Renames, not {other:?}"),
            )),
        }
    }
}

fn rostered(ctx: &QueryCtx, program: ProgramId) -> Reply {
    Reply::Program {
        height: ctx.env().height,
        entry: Some(Entry {
            program,
            code: ROSTERED,
            params: Vec::new(),
        }),
    }
}

pub struct Rostered;

pub const ROSTERED: abi::BlobId = abi::BlobId::Sha256([9; 32]);

impl Program for Rostered {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Query;
    type Reply = Reply;

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Program(program) => Ok(rostered(ctx, program)),
            Query::Renames(_) => Ok(Reply::Renames(Vec::new())),
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's roster answers only Program and Renames, not {other:?}"),
            )),
        }
    }
}
