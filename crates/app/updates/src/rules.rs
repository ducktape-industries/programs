//! Which of the changes named stand scheduled in programs, and the refusal where only some do.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply, wrong_state};
use programs_contract::{PageRequest, Pending, Query as ProgramsQuery, Reply as ProgramsReply};

use crate::Named;

pub(crate) fn whole(ctx: &ExecCtx, changes: Vec<Named>) -> Result<(), Error> {
    let sent = changes.len();
    let standing = scheduled(ctx, changes)?;
    let all_or_none = standing.is_empty() || standing.len() == sent;
    if all_or_none {
        return Ok(());
    }
    let standing: Vec<&str> = standing
        .iter()
        .map(|named| named.program.as_str())
        .collect();
    Err(wrong_state(format!(
        "of {sent} changes sent together only {} would stand scheduled, so none is kept: programs refused the rest, or votes for them are still being counted",
        standing.join(", ")
    )))
}

pub(crate) fn scheduled(ctx: &QueryCtx, changes: Vec<Named>) -> Result<Vec<Named>, Error> {
    let waiting = waiting(ctx)?;
    Ok(changes
        .into_iter()
        .filter(|named| waiting.contains(named))
        .collect())
}

fn waiting(ctx: &QueryCtx) -> Result<Vec<Named>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let mut waiting = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let asked = ProgramsQuery::Scheduled { page };
        let page = match ctx.query::<ProgramsQuery, ProgramsReply>(&programs, &asked)? {
            ProgramsReply::Scheduled(page) => page,
            other => return Err(unexpected_reply(&programs, "Scheduled", &other)),
        };
        waiting.extend(page.items.iter().filter_map(named));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(waiting),
        }
    }
}

fn named(pending: &Pending) -> Option<Named> {
    Some(Named {
        height: pending.height,
        program: pending.change.lands()?.to_owned(),
        code: pending.change.code()?,
    })
}
