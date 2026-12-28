//! The program: it refuses every op, since it keeps nothing, and answers its one query with nothing.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx, invalid};

use crate::{Op, PROGRAM, Query, Reply};

pub struct Languages;

impl Program for Languages {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[crate::ROLE];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools {
            about: "The programming languages this network adds to those every app can colour in code: more names and extensions for a language the app knows (Makefile, Cargo.lock, .plist), and whole languages it lacks (WGSL). It keeps nothing on chain and takes no op: the app reads them out of its code. To add or change one, put it in this program's assets, as its README says, build it and Set the new code; every app on the network follows, with no update of its own. A network that wants another set gives the languages role to a program of its own.",
            ..Tools::default()
        }
    }

    fn execute(_: &ExecCtx, (): Op) -> Result<(), Error> {
        Err(invalid(
            "the languages program keeps nothing on chain and takes no op",
        ))
    }

    fn query(_: &QueryCtx, (): Query) -> Result<Reply, Error> {
        Ok(())
    }
}
