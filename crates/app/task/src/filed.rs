//! Where a task opened under a parent sits in the workspace: task files it, as itself, last under
//! the parent's address, through the program that fills the hierarchy role.
use ::program::{Error, ExecCtx, ProgramId, Reply, invalid};
use hierarchy::{Filing, Op, Parent, Spot};

use crate::TaskId;

pub(crate) struct Placing {
    workspace: ProgramId,
    filing: Filing,
}

pub(crate) fn placing_in_workspace(
    ctx: &ExecCtx,
    task: TaskId,
    parent: String,
) -> Result<Placing, Error> {
    let workspace = ctx.env().role(hierarchy::ROLE)?.clone();
    let program = &ctx.env().program;
    let number = task.to_string();
    let address = ducklink::path(program, &[number.as_str()]).ok_or_else(|| {
        invalid(format!(
            "{program} spells no workspace address for task {task}"
        ))
    })?;
    let filing = Filing {
        address,
        parent: Parent::Entry(parent),
        spot: Spot::Last,
    };
    Ok(Placing { workspace, filing })
}

pub(crate) fn file_in_workspace(ctx: &ExecCtx, placing: Placing) {
    let op = Op::File {
        filings: vec![placing.filing],
    };
    ctx.emit(placing.workspace, &op, Reply::None);
}
