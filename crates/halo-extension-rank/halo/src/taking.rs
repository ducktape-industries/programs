//! The rankers added to this node, taken under HOLD each time they move, read at the run's head:
//! each waiting one's key is opened by the host for this placement and said Ready when it opens as
//! text, or Failed with why, naming the seal it opened; a follow left unanswered fails what it added.
use abi::role::halo::FollowAsk;
use contract::{Op, State};
use program::{Ctx, Error};

use crate::hosted;

pub(crate) const FOLLOWED: u32 = 1;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![rank::WAITING.key(&node.to_vec())],
    }
}

pub(crate) fn state_of(name: &str, opened: Result<Vec<u8>, String>) -> State {
    let key = opened.and_then(|bytes| {
        String::from_utf8(bytes).map_err(|_| format!("ranker {name}'s key is not text"))
    });
    match key {
        Ok(key) if !key.trim().is_empty() => State::Ready,
        Ok(_) => State::Failed(format!("ranker {name}'s key is empty")),
        Err(why) => State::Failed(why),
    }
}

pub(crate) async fn taken(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    hosted::hold(ctx).await?;
    let node = node.to_vec();
    let waiting = rank::WAITING.rows_of(ctx, &ctx.env().program, rank::WAITING.prefix_of(&node))?;
    for (_, name) in waiting {
        let Some(kept) = rank::POOL.row_of(ctx, &ctx.env().program, &name)? else {
            continue;
        };
        let seal = ctx.sha256(kept.sealed.clone());
        let opened = hosted::opened(ctx, kept.sealed)
            .await
            .map_err(|error| format!("ranker {name}'s key did not open: {}", error.message));
        let state = state_of(&name, opened);
        hosted::submit(ctx, &Op::Ranker { name, seal, state }).await?;
    }
    Ok(())
}

pub(crate) fn added_waiting(writes: &[(Vec<u8>, Option<Vec<u8>>)]) -> Result<Vec<String>, Error> {
    (writes.iter())
        .filter(|(raw, value)| value.is_some() && rank::WAITING.owns(raw))
        .map(|(raw, _)| rank::WAITING.key_of(raw).map(|(_, name)| name))
        .collect()
}

pub(crate) async fn unanswered(
    ctx: &Ctx,
    node: &[u8],
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
    why: String,
) -> Result<(), Error> {
    hosted::hold(ctx).await?;
    for name in added_waiting(writes)? {
        let waiting = (node.to_vec(), name.clone());
        if !rank::WAITING.row_of(ctx, &ctx.env().program, &waiting)? {
            continue;
        }
        let Some(kept) = rank::POOL.row_of(ctx, &ctx.env().program, &name)? else {
            continue;
        };
        let seal = ctx.sha256(kept.sealed);
        let state = State::Failed(why.clone());
        hosted::submit(ctx, &Op::Ranker { name, seal, state }).await?;
    }
    Ok(())
}
