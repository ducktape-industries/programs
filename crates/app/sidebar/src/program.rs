//! The program: it refuses every op, since it keeps nothing, and answers its one query with nothing.

use ::program::{Error, ExecCtx, Program, QueryCtx, invalid};

use crate::{Op, PROGRAM, Query, Reply};

pub struct Sidebar;

impl Program for Sidebar {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn execute(_: &ExecCtx, (): Op) -> Result<(), Error> {
        Err(invalid(
            "the sidebar program keeps nothing on chain and takes no op",
        ))
    }

    fn query(_: &QueryCtx, (): Query) -> Result<Reply, Error> {
        Ok(())
    }
}

#[cfg(feature = "program")]
::program::export!(Sidebar);
