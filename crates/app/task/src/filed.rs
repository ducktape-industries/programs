//! What task tells the program filling the hierarchy role: each task opened is registered for
//! everyone, one opened under a parent with that parent, or the resource a message it names was said
//! in, to be filed under where it may, and the tasks opened before a page at a time.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};
use conversations_contract::{Address, Resource};
use hierarchy_contract::{Op, Parent, Registration};

use crate::said::{Message, message};
use crate::state::TASKS;
use crate::{PageRequest, TaskId};

#[derive(Default)]
pub(crate) struct Made {
    pub asked_by: Option<(String, Message)>,
    pub under: Option<String>,
}

pub(crate) fn made_in(ctx: &QueryCtx, parent: String) -> Result<Made, Error> {
    let asked_by = conversations_contract::this_chain(ctx)
        .and_then(|chain| ducklink::on_chain(&chain.authority(), &parent))
        .and_then(|link| message(ctx, &link).map(|message| (link, message)));
    let under = match &asked_by {
        Some((_, message)) => filed_as(ctx, &message.at.resource)?,
        None => Some(parent),
    };
    Ok(Made { asked_by, under })
}

fn filed_as(ctx: &QueryCtx, resource: &Resource) -> Result<Option<String>, Error> {
    let program = conversations_contract::PROGRAM;
    let asked = conversations_contract::Query::PlaceLabel {
        at: Address::of(resource.clone()),
    };
    let label = match ctx.query(program, &asked)? {
        conversations_contract::Reply::Label(label) => label,
        other => return Err(unexpected_reply(program, "PlaceLabel", &other)),
    };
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
