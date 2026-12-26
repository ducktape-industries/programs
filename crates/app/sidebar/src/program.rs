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
            about: "The app's sidebar: what a person opens the network with, their rooms, pages, tasks and unread marks in one list. It keeps nothing on chain and takes no op; its view reads the other programs, and each person's own arrangement stays on their device. A network that wants another sidebar gives the sidebar role to another program.",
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
            "the sidebar program keeps nothing on chain and takes no op",
        ))
    }

    fn query(_: &QueryCtx, (): Query) -> Result<Reply, Error> {
        Ok(())
    }
}
