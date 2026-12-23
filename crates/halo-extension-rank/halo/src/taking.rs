//! The rankers added to this node, taken under HOLD each time they move, read at the run's head:
//! each waiting one's seal is opened by the host for this placement and said Ready when it names that
//! ranker, its owner and its url, or Failed with why; a follow left unanswered fails what it added.
use abi::role::halo::FollowAsk;
use contract::{Op, State};
use program::{Ctx, Error};
use rank::Kept;
use serde::Deserialize;

use crate::hosted;

pub(crate) const FOLLOWED: u32 = 1;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![rank::WAITING.key(&node.to_vec())],
    }
}

/// What a ranker's seal holds: its key, and the ranker, owner and url it was sealed for.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    ranker: String,
    owner: u64,
    url: String,
    key: String,
}

pub(crate) fn state_of(name: &str, kept: &Kept, opened: Result<Vec<u8>, String>) -> State {
    match opened.and_then(|bytes| sealed_for(name, kept, &bytes)) {
        Ok(()) => State::Ready,
        Err(why) => State::Failed(why),
    }
}

fn sealed_for(name: &str, kept: &Kept, opened: &[u8]) -> Result<(), String> {
    let sealed: Sealed = serde_json::from_slice(opened).map_err(|_| {
        format!("ranker {name}'s seal holds no {{ranker, owner, url, key}}: seal it again")
    })?;
    let own = sealed.ranker == name && sealed.owner == kept.owner && sealed.url == kept.url;
    if !own {
        return Err(format!(
            "ranker {name}'s seal was made for another ranker, account or url"
        ));
    }
    match sealed.key.trim().is_empty() {
        true => Err(format!("ranker {name}'s key is empty")),
        false => Ok(()),
    }
}

pub(crate) fn key_in(name: &str, opened: Vec<u8>) -> Result<String, String> {
    if let Ok(sealed) = serde_json::from_slice::<Sealed>(&opened) {
        return Ok(sealed.key.trim().to_owned());
    }
    let key = String::from_utf8(opened).map_err(|_| format!("ranker {name}'s key is not text"))?;
    Ok(key.trim().to_owned())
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
        let opened = hosted::opened(ctx, kept.sealed.clone())
            .await
            .map_err(|error| format!("ranker {name}'s seal did not open: {}", error.message));
        let state = state_of(&name, &kept, opened);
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
