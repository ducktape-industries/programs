//! What task tells the program filling the hierarchy role: each task opened is registered for
//! everyone, one opened under a parent with that parent, or the resource a message it names was said
//! in, to be filed under where it may, and one opened under none with who opens it; one that finishes
//! or is opened again is told of again, and the tasks opened before are, a page at a time, with nobody
//! as their maker, so that moves none.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use messaging_trait::Resource;
use resource_trait::What;

use crate::said::{Message, message};
use crate::state::TASKS;
use crate::{PageRequest, TaskId};

#[derive(Default)]
pub(crate) struct Made {
    pub asked_by: Option<(String, Message)>,
    pub under: Option<String>,
    /// Who opens it, where they name no parent. One opened under a parent tells no maker, since it
    /// opens though it may not go there, and a maker's would be refused.
    pub by: Option<AccountNumber>,
}

pub(crate) fn made_under_nothing(ctx: &ExecCtx) -> Result<Made, Error> {
    Ok(Made {
        by: Some(ctx.sender_account()?),
        ..Made::default()
    })
}

pub(crate) fn made_in(ctx: &QueryCtx, parent: String) -> Result<Made, Error> {
    let asked_by = messaging_trait::this_chain(ctx)
        .and_then(|chain| ducklink::on_chain(&chain.authority(), &parent))
        .and_then(|link| message(ctx, &link).map(|message| (link, message)));
    let under = match &asked_by {
        Some((_, message)) => filed_as(ctx, &message.at.resource)?,
        None => Some(parent),
    };
    Ok(Made {
        asked_by,
        under,
        by: None,
    })
}

fn filed_as(ctx: &QueryCtx, resource: &Resource) -> Result<Option<String>, Error> {
    let what = What::Object {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
        part: Vec::new(),
    };
    let program = resource.program.as_str().into();
    let described = resource_trait::describe(ctx, &program, what)?.flatten();
    let label = described.and_then(|described| described.label);
    Ok(label.and_then(|label| {
        let tail: Vec<&str> = label.path.iter().map(String::as_str).collect();
        ducklink::path(&resource.program, &tail)
    }))
}

fn address_of(ctx: &ExecCtx, task: TaskId) -> Result<String, Error> {
    let program = &ctx.env().program;
    let number = task.to_string();
    ducklink::path(program, &[number.as_str()]).ok_or_else(|| {
        invalid(format!(
            "{program} spells no workspace address for task {task}"
        ))
    })
}

fn telling(
    ctx: &ExecCtx,
    task: TaskId,
    under: Option<String>,
    by: Option<AccountNumber>,
) -> Result<hierarchy_trait::Made, Error> {
    Ok(hierarchy_trait::Made {
        address: address_of(ctx, task)?,
        members: Vec::new(),
        under,
        by,
    })
}

pub(crate) fn register_opened(
    ctx: &ExecCtx,
    task: TaskId,
    under: Option<String>,
    by: Option<AccountNumber>,
) -> Result<(), Error> {
    hierarchy_trait::made(ctx, vec![telling(ctx, task, under, by)?]);
    Ok(())
}

/// Whoever keeps the hierarchy asks how the task stands now.
pub(crate) fn tell_again(ctx: &ExecCtx, task: TaskId) -> Result<(), Error> {
    register_opened(ctx, task, None, None)
}

pub(crate) fn register_a_page(ctx: &ExecCtx, list: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = TASKS.range(ctx, list)?;
    let tasks = (walked.items.iter())
        .map(|(task, _)| telling(ctx, *task, None, None))
        .collect::<Result<Vec<_>, Error>>()?;
    hierarchy_trait::made(ctx, tasks);
    Ok(walked.next)
}
