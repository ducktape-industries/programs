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
            about: "Colours for code the app shows in one colour: a file name it doesn't know (Makefile, Cargo.lock, .plist) or a language it lacks (WGSL). Every app colours over a hundred languages by itself, and a code block often only wants the right word after its opening fence, so try that first. This program holds what this network adds to them. It keeps nothing on chain and takes no op, since the app reads the additions out of its code: adding one is a new version of it, and every app on the network follows with no update of its own. Guide: ## Add a name for a language, ## Add a whole language.",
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
