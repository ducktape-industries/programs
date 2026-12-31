//! The links of a task that lead outside the network. An address of the web is kept as the link of the thing
//! it is here, and whoever keeps those things is told what a task links there, each link by itself, for as
//! long as everybody reads the task. Of a task kept for one account it is told nothing.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, wrong_state};
use outside_trait::{is_an_address, leads_outside, link_of, spot_of, thing_at};

use crate::heard::is_kept;
use crate::rules::duck_link;
use crate::state::{LINKED_AT, LINKS};
use crate::{TaskId, TaskRow, resource};

/// A link as a task keeps it.
pub(crate) fn address(ctx: &QueryCtx, task: TaskId, given: &str) -> Result<String, Error> {
    match is_an_address(given) {
        true => address_in(ctx, given, !is_kept(ctx, task)?),
        false => duck_link(ctx, given),
    }
}

/// A link as a task that everyone reads, or one account alone, keeps it.
pub(crate) fn address_in(ctx: &QueryCtx, given: &str, is_everyones: bool) -> Result<String, Error> {
    let thing = match is_an_address(given) {
        true => link_of(ctx, given, is_everyones)?,
        false => None,
    };
    match thing {
        Some(link) => Ok(link),
        None => duck_link(ctx, given),
    }
}

/// Tells what a task that everyone reads links: a thing outside by the address it was given as, since that
/// says more of it than its link.
pub(crate) fn linked(
    ctx: &ExecCtx,
    task: TaskId,
    link: &str,
    given: &str,
    by: AccountNumber,
) -> Result<(), Error> {
    tell(ctx, task, link, by, vec![given.to_owned()])
}

pub(crate) fn unlinked(
    ctx: &ExecCtx,
    task: TaskId,
    link: &str,
    by: AccountNumber,
) -> Result<(), Error> {
    tell(ctx, task, link, by, Vec::new())
}

fn tell(
    ctx: &ExecCtx,
    task: TaskId,
    link: &str,
    by: AccountNumber,
    links: Vec<String>,
) -> Result<(), Error> {
    if leads_outside(ctx, link)? {
        let spot = spot_of(ctx, resource(task), link);
        outside_trait::tell(ctx, spot, by, links);
    }
    Ok(())
}

/// Tells of all a task links once it is another's to read: everyone's, or from now on one account's alone.
pub(crate) fn read_by_others(
    ctx: &ExecCtx,
    task: &TaskRow,
    owner: Option<AccountNumber>,
) -> Result<(), Error> {
    for key in LINKS.scan(ctx, LINKS.prefix_of(&task.id))? {
        let by = LINKED_AT.get(ctx, &key)?.unwrap_or(task.created).by;
        let link = &key.1;
        match owner {
            None => linked(ctx, task.id, link, link, by)?,
            Some(_) => unlinked(ctx, task.id, link, by)?,
        }
    }
    Ok(())
}

/// Refuses to have a task depend on a thing outside that nobody looks at: how one stands is looked at only
/// while something everyone here reads links it.
pub(crate) fn is_looked_at(ctx: &QueryCtx, link: &str) -> Result<(), Error> {
    let is_kept_up =
        !leads_outside(ctx, link)? || thing_at(ctx, link)?.is_some_and(|thing| !thing.is_left);
    match is_kept_up {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "nothing everyone here reads links {link}, so nobody looks how it stands and a wait there would never end: link it in a task or a room everyone reads first"
        ))),
    }
}
