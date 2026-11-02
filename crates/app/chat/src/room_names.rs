//! The names a network's rooms take: patterns the validators' vote or chat's name holder sets, which
//! every room a person names, opening or renaming it, must match.
use ::program::{Error, ExecCtx, QueryCtx, invalid};

use crate::state::ROOM_NAMES;

pub(crate) fn set(ctx: &ExecCtx, patterns: Vec<String>) -> Result<(), Error> {
    ::programs::by_the_vote_or_the_names_holder(ctx, "sets the names its rooms take")?;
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
