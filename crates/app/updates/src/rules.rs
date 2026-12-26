//! Which of the changes named stand scheduled in programs, and the refusal where only some do,
//! naming the smaller part and each change that waits for another block than the one named.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unexpected_reply, wrong_state};
use programs_contract::{PageRequest, Pending, Query as ProgramsQuery, Reply as ProgramsReply};

use crate::{Brought, Named};

const UNTAKEN: &str = "programs refused some of them, or votes for some are still being counted";

struct Waits {
    named: Named,
    by: Option<AccountNumber>,
}

fn all_at(changes: &[Brought], height: u64) -> Vec<Named> {
    let named = changes.iter().map(|brought| Named {
        height,
        program: brought.program.clone(),
        code: brought.code,
    });
    named.collect()
}

pub(crate) fn whole(ctx: &ExecCtx, changes: Vec<Named>) -> Result<(), Error> {
    all_or_none(&waiting(ctx)?, &changes)
}

/// The block that most of `changes` wait for is the one the rest are held to.
pub(crate) fn whole_now(ctx: &ExecCtx, changes: &[Brought], passes: bool) -> Result<(), Error> {
    let waiting = waiting(ctx)?;
    let is_one_of_them =
        |waits: &&Waits| all_at(changes, waits.named.height).contains(&waits.named);
    let blocks = waiting.iter().filter(is_one_of_them);
    let blocks = blocks.map(|waits| waits.named.height);
    let waits_there = |height: &u64| {
        let named = all_at(changes, *height).into_iter();
        named.filter(|named| stands(&waiting, named)).count()
    };
    match blocks.max_by_key(waits_there) {
        Some(height) => all_or_none(&waiting, &all_at(changes, height)),
        None if passes => Err(wrong_state(format!(
            "none of the {} changes sent together is scheduled though the votes for them passed: programs refused them all",
            changes.len()
        ))),
        None => Ok(()),
    }
}

fn all_or_none(waiting: &[Waits], changes: &[Named]) -> Result<(), Error> {
    let (standing, missing): (Vec<&Named>, Vec<&Named>) =
        changes.iter().partition(|named| stands(waiting, named));
    let is_whole = standing.is_empty() || missing.is_empty();
    if is_whole {
        return Ok(());
    }
    let elsewhere: Vec<String> = missing
        .iter()
        .filter_map(|named| waits_elsewhere(waiting, named))
        .collect();
    let some_untaken = elsewhere.len() < missing.len();
    let untaken = some_untaken.then(|| UNTAKEN.to_owned());
    let why: Vec<String> = elsewhere.into_iter().chain(untaken).collect();
    let (fewer, stand) = match missing.len() <= standing.len() {
        true => (missing, "every one but"),
        false => (standing, "only"),
    };
    let fewer: Vec<&str> = fewer.iter().map(|named| named.program.as_str()).collect();
    Err(wrong_state(format!(
        "of {} changes sent together {stand} {} would stand scheduled, so none is kept: {}",
        changes.len(),
        fewer.join(", "),
        why.join("; ")
    )))
}

fn stands(waiting: &[Waits], named: &Named) -> bool {
    waiting.iter().any(|waits| waits.named == *named)
}

fn waits_elsewhere(waiting: &[Waits], named: &Named) -> Option<String> {
    let the_same_code = |waits: &&Waits| {
        let Named { program, code, .. } = &waits.named;
        (program, code) == (&named.program, &named.code)
    };
    let waits = waiting.iter().find(the_same_code)?;
    let who = match waits.by {
        Some(account) => format!("account {account}"),
        None => "the validators' vote".to_owned(),
    };
    Some(format!(
        "{who} scheduled {} already, for block {}",
        named.program, waits.named.height
    ))
}

pub(crate) fn scheduled(ctx: &QueryCtx, changes: Vec<Named>) -> Result<Vec<Named>, Error> {
    let waiting = waiting(ctx)?;
    Ok(changes
        .into_iter()
        .filter(|named| stands(&waiting, named))
        .collect())
}

fn waiting(ctx: &QueryCtx) -> Result<Vec<Waits>, Error> {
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
        waiting.extend(page.items.iter().filter_map(waits));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(waiting),
        }
    }
}

fn waits(pending: &Pending) -> Option<Waits> {
    Some(Waits {
        named: Named {
            height: pending.height,
            program: pending.change.lands()?.to_owned(),
            code: pending.change.code()?,
        },
        by: pending.by,
    })
}
