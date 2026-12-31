//! The network's context as conversations were told it before their system prompt carried it: as an
//! input of their own, whose last telling each had a row of. It counts as told with the prompt from a
//! conversation's next call on, and a walk brings the rows of all the others.
use ::program::{Error, ExecCtx};
use store::Map;

use crate::agents::harnessed_agent;
use crate::kept_system;
use crate::network_context::{ContextTold, words_of};
use crate::threads::lasting;

pub(crate) const TOLD: Map<u64, ContextTold> = Map::new("network-context-told/");

pub(crate) fn joins_the_prompt(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    let Some(told) = TOLD.get(ctx, &thread)? else {
        return Ok(());
    };
    TOLD.remove(ctx, &thread);
    joined(ctx, thread, &told)
}

pub(crate) fn page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = moves::take(ctx, &[TOLD.prefix()], after, limit);
    for (_, row) in &page.rows {
        let thread = TOLD.key_of(&row.key)?;
        let told =
            ::program::decoded("harness", "the context a conversation was told", &row.value)?;
        joined(ctx, thread, &told)?;
    }
    Ok(page.next)
}

fn joined(ctx: &ExecCtx, thread: u64, told: &ContextTold) -> Result<(), Error> {
    let Some(open) = lasting(ctx, thread)?.filter(|row| !row.closed) else {
        return Ok(());
    };
    let Some(agent) = harnessed_agent(ctx, open.agent)? else {
        return Ok(());
    };
    match words_of(ctx, told, &agent) {
        Some(words) => kept_system::was_told(ctx, thread, words),
        None => Ok(()),
    }
}
