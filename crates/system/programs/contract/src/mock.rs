//! The programs role as native tests read it: `Renamer` answers the renames its op sets, and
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
        let Query::Renames(_) = query else {
            return Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's programs role answers only Renames, not {query:?}"),
            ));
        };
        let renames = match ctx.get(RENAMES) {
            Some(bytes) => abi::decode(&bytes).map_err(program::kernel::error_from)?,
            None => Vec::new(),
        };
        Ok(Reply::Renames(renames))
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
            Query::Program(program) => {
                let entry = Entry {
                    program,
                    code: ROSTERED,
                    params: Vec::new(),
                };
                let height = ctx.env().height;
                Ok(Reply::Program {
                    height,
                    entry: Some(entry),
                })
            }
            Query::Renames(_) => Ok(Reply::Renames(Vec::new())),
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's roster answers only Program and Renames, not {other:?}"),
            )),
        }
    }
}
