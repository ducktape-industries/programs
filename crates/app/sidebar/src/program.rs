//! The program: it refuses every op, since it keeps nothing, and answers its one query with nothing.

use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx, invalid};

use crate::{Op, PROGRAM, Query, Reply};

pub struct Sidebar;

impl Program for Sidebar {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[sidebar_contract::ROLE];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools {
            about: "The app's sidebar, where a person finds everything on this network: what waits on them, what they have open (Desk), the shared folders (Workspace), every app (Resources), and search. Read its guide when somebody asks where something went, why something is not in their list, or how to keep, group or clear what is there: ## Where things are. It keeps nothing here and takes no op: what a person arranged is sealed to their own devices, so you can tell them how, never do it. To put a thing in front of somebody, file it (hierarchy) or mention them (conversations). A program is found, listed and glanced at by answering the queries in ## Have your program show here.",
            ..Tools::default()
        }
    }

    const REQUIRES: Requires = Requires {
        programs: &["ducktape-industries/conversations"],
        roles: &["notifications", "hierarchy"],
        halo: None,
    };

    fn execute(_: &ExecCtx, (): Op) -> Result<(), Error> {
        Err(invalid(
            "the sidebar takes no op: file a thing in hierarchy or mention somebody to put it before them, and tell them how to arrange the rest",
        ))
    }

    fn query(_: &QueryCtx, (): Query) -> Result<Reply, Error> {
        Ok(())
    }
}
