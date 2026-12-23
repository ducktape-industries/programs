//! What task tells the program filling the hierarchy role: each task opened is registered for
//! everyone, one opened under a parent with that parent for the workspace to file it under where it
//! may, and the tasks opened before are registered a page at a time.
use ::program::{Error, ExecCtx, invalid};
use hierarchy_contract::{Op, Parent, Registration};

use crate::state::TASKS;
use crate::{PageRequest, TaskId};

fn address_of(ctx: &ExecCtx, task: TaskId) -> Result<String, Error> {
    let program = &ctx.env().program;
    let number = task.to_string();
    ducklink::path(program, &[number.as_str()]).ok_or_else(|| {
        invalid(format!(
            "{program} spells no workspace address for task {task}"
        ))
    })
}

fn registration(ctx: &ExecCtx, task: TaskId, under: Option<Parent>) -> Result<Registration, Error> {
    Ok(Registration {
        address: address_of(ctx, task)?,
        members: Vec::new(),
        under,
    })
}

fn tell(ctx: &ExecCtx, resources: Vec<Registration>) {
    if resources.is_empty() {
        return;
    }
    hierarchy_contract::tell_the_workspace(ctx, &Op::Register { resources });
}

pub(crate) fn register_opened(
    ctx: &ExecCtx,
    task: TaskId,
    parent: Option<String>,
) -> Result<(), Error> {
    let under = parent.map(Parent::Entry);
    tell(ctx, vec![registration(ctx, task, under)?]);
    Ok(())
}

pub(crate) fn registers_all(ctx: &ExecCtx) {
    hierarchy_contract::tell_the_workspace(ctx, &Op::RegistersAll);
}

pub(crate) fn register_existing(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let next = register_a_page(ctx, &list)?;
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}

pub(crate) fn register_a_page(ctx: &ExecCtx, list: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = TASKS.range(ctx, list)?;
    let resources = (walked.items.iter())
        .map(|(task, _)| registration(ctx, *task, None))
        .collect::<Result<Vec<_>, Error>>()?;
    tell(ctx, resources);
    if walked.next.is_none() {
        registers_all(ctx);
    }
    Ok(walked.next)
}
