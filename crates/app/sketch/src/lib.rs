//! Sketch: a numbered board of editable objects. A person and an agent submit the same actions.
mod edit;
mod history;
mod read;
mod state;
#[cfg(test)]
mod tests;
mod workspace;

use program::tools::Tools;
use program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
pub use sketch_contract::*;

pub struct Sketch;

impl Program for Sketch {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [program::schema::Table] = state::TABLES;
    const ASKS: program::implements::Traits = program::asks!();
    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }
    fn init(_: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }
    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        edit::execute(ctx, op)
    }
    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        read::query(ctx, query)
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Create { title, .. } => (
            "Create a sketch".to_owned(),
            vec![field("title", Value::text(title.clone()))],
        ),
        Op::Edit { edit, .. } => (
            format!("Edit sketch {}", edit.board),
            vec![field("actions", Value::count(edit.actions.len() as u64))],
        ),
        Op::Reverse { board, action, .. } => (
            format!("Change sketch {board} history"),
            vec![field("action", Value::text(format!("{action:?}")))],
        ),
    };
    describe::Description { title, fields }
}
