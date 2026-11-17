//! The programs role as a native test of a program's `Migrate` reads it: its op sets the renames.
use program::{Error, ExecCtx, Program, ProgramId, QueryCtx, code};

use crate::{Query, Reply};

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
