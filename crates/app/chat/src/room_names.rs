//! The names a network's rooms take: patterns the validators' vote or chat's name holder sets, which
//! every room a person names, opening or renaming it, must match.
use ::program::{Error, ExecCtx, Principal, QueryCtx, invalid, unauthorized, unexpected_reply};

use crate::state::ROOM_NAMES;

pub(crate) fn set(ctx: &ExecCtx, patterns: Vec<String>) -> Result<(), Error> {
    set_by_the_vote_or_the_names_holder(ctx)?;
    ROOM_NAMES.put(ctx, &patterns);
    Ok(())
}

pub(crate) fn admits(ctx: &QueryCtx, channel_id: &str, name: &str) -> Result<(), Error> {
    let named_by_its_program = crate::namespace::program(channel_id).is_some();
    if named_by_its_program {
        return Ok(());
    }
    let patterns = ROOM_NAMES.get(ctx)?.unwrap_or_default();
    if patterns.is_empty() {
        return Ok(());
    }
    if patterns.iter().any(|pattern| matches(pattern, name)) {
        return Ok(());
    }
    Err(invalid(format!(
        "a room here is named as one of {} (* stands for any run of characters): {name:?} matches none",
        patterns.join(", ")
    )))
}

pub(crate) fn matches(pattern: &str, name: &str) -> bool {
    let mut pieces = pattern.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        return rest.is_empty();
    };
    for piece in middle {
        let Some(at) = rest.find(piece) else {
            return false;
        };
        rest = &rest[at + piece.len()..];
    }
    rest.ends_with(last)
}

fn set_by_the_vote_or_the_names_holder(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let programs = env.role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs::Query::Owner(env.program.clone());
    let holder = match ctx.query::<::programs::Query, ::programs::Reply>(&programs, &asked)? {
        ::programs::Reply::Owner { holder, .. } => holder,
        other => return Err(unexpected_reply(&programs, "Owner", &other)),
    };
    let account = env.sender.as_ref().and_then(Principal::account);
    match (account, holder) {
        (Some(account), Some(holder)) if holder.lists(account) => Ok(()),
        _ => Err(unauthorized(format!(
            "only the validators' vote or an account holding the name {} (programs Owner) sets the names its rooms take",
            env.program
        ))),
    }
}
