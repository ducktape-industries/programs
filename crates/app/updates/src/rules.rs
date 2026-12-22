//! Which of the changes named stand scheduled in programs, and the refusal where only some do,
//! naming the smaller part.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply, wrong_state};
use programs_contract::{PageRequest, Pending, Query as ProgramsQuery, Reply as ProgramsReply};

use crate::Named;

pub(crate) fn whole(ctx: &ExecCtx, changes: Vec<Named>) -> Result<(), Error> {
    let waiting = waiting(ctx)?;
    let (standing, missing): (Vec<&Named>, Vec<&Named>) =
        changes.iter().partition(|named| waiting.contains(named));
    let all_or_none = standing.is_empty() || missing.is_empty();
    if all_or_none {
        return Ok(());
    }
    let (fewer, stand) = match missing.len() <= standing.len() {
        true => (missing, "every one but"),
        false => (standing, "only"),
    };
    let fewer: Vec<&str> = fewer.iter().map(|named| named.program.as_str()).collect();
    Err(wrong_state(format!(
        "of {} changes sent together {stand} {} would stand scheduled, so none is kept: programs refused some of them, or votes for some are still being counted",
        changes.len(),
        fewer.join(", ")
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
