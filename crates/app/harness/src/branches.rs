//! A branch: a conversation forked from an agent's canonical one to answer one chat thread, whose
//! closing words after each answer it finishes reach the canonical one as a single input.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
use store::Map;

use crate::conversations::{binding, current};
use crate::state::THREADS;
use crate::{Body, Said, ThreadRow};

pub(crate) const BRANCHES: Map<u64, u64> = Map::new("branches/");

pub(crate) fn opened(ctx: &ExecCtx, branch: u64, canonical: u64) {
    BRANCHES.put(ctx, &branch, &canonical);
}

pub(crate) fn canonical_of(ctx: &QueryCtx, branch: u64) -> Result<Option<u64>, Error> {
    BRANCHES.get(ctx, &branch)
}

pub(crate) fn closing_words(said: &[Said]) -> String {
    let words: Vec<&str> = said
        .iter()
        .filter_map(|said| match said {
            Said::Text(text) | Said::Cited { text, .. } => Some(text.as_str()),
            Said::Thinking { .. }
            | Said::RedactedThinking(_)
            | Said::ToolUse { .. }
            | Said::ServerToolUse { .. }
            | Said::ServerToolResult(_) => None,
        })
        .collect();
    words.concat().trim().to_owned()
}

pub(crate) fn merged(ctx: &ExecCtx, branch: &ThreadRow, essentials: &str) -> Result<(), Error> {
    if essentials.is_empty() {
        return Ok(());
    }
    if !BRANCHES.has(ctx, &branch.id) {
        return Ok(());
    }
    let Some(mut canonical) = current(ctx, branch.agent)? else {
        return Ok(());
    };
    let place = match binding(ctx, branch)? {
        Some(place) => place.words(),
        None => branch.place.clone(),
    };
    let text = format!(
        "Your branch, conversation {id} bound to {place}, finished an answer. Its essentials:\n{essentials}",
        id = branch.id,
    );
    let body = Body::Light {
        author: Principal::Account(branch.agent),
        text,
    };
    crate::turns::say(ctx, &mut canonical, body)?;
    THREADS.put(ctx, &canonical.id, &canonical);
    Ok(())
}
