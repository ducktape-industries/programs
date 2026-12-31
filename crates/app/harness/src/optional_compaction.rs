//! A compaction the next answer would fit without, asked as a thread's context reached its agent's
//! `compact_at`, or as a long thread goes to another account: when no answer comes for it, the turn behind
//! it is asked uncompacted, and the thread is due to compact again before the turn after that.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

pub(crate) const OPTIONAL: Map<u64, OptionalCompaction> = Map::new("optional-compaction/");

pub(crate) const MOVING_COMPACTION_TOKENS: u64 = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize, BorshSchema)]
pub(crate) enum OptionalCompaction {
    Due,
    Failed,
}

pub(crate) fn passed_over(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let kept = OPTIONAL.get(ctx, &thread)?;
    Ok(kept == Some(OptionalCompaction::Failed))
}

pub(crate) fn due(ctx: &ExecCtx, thread: u64, optional: bool) -> Result<(), Error> {
    let kept = OPTIONAL.get(ctx, &thread)?;
    match (optional, kept) {
        (true, _) => OPTIONAL.put(ctx, &thread, &OptionalCompaction::Due),
        (false, Some(OptionalCompaction::Due)) => OPTIONAL.remove(ctx, &thread),
        (false, _) => {}
    }
    Ok(())
}

pub(crate) fn failed(ctx: &ExecCtx, thread: u64) -> Result<bool, Error> {
    let optional = OPTIONAL.get(ctx, &thread)? == Some(OptionalCompaction::Due);
    if optional {
        pass_over(ctx, thread);
    }
    Ok(optional)
}

pub(crate) fn pass_over(ctx: &ExecCtx, thread: u64) {
    OPTIONAL.put(ctx, &thread, &OptionalCompaction::Failed);
}

pub(crate) fn cleared(ctx: &ExecCtx, thread: u64) {
    OPTIONAL.remove(ctx, &thread);
}
