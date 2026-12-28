//! Recorded public diagnostics for successful chat posts, with where each post's conversation is.
pub(crate) use harness_contract::{PostDetails, PostFacts, PostTurn};
use identity_contract::AccountNumber;
use program::{Error, ExecCtx, QueryCtx};
use std::collections::BTreeMap;

use crate::conversations::{binding, current};

use crate::sight::Sight;
use crate::state::{POST_ORIGINS, POST_THINKING, POST_TURNS, THREADS};

use crate::{PageRequest, PageResponse, Said};

pub(crate) fn recorded(
    ctx: &ExecCtx,
    thread: u64,
    said: &[Said],
    thinking: Option<crate::Thinking>,
    turn: &PostTurn,
) {
    for item in said {
        if let Said::ToolUse { id, .. } = item {
            let key = (thread, id.clone());
            if !POST_TURNS.has(ctx, &key) {
                POST_TURNS.put(ctx, &key, turn);
                if let Some(level) = thinking {
                    POST_THINKING.put(ctx, &key, &level);
                }
            }
        }
    }
}

pub(crate) fn read(
    ctx: &QueryCtx,
    sight: &Sight,
    messages: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<PostDetails>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&messages))?;
    let selected = listing.slice(&messages)?;
    let mut currents: BTreeMap<AccountNumber, Option<u64>> = BTreeMap::new();
    let mut items = Vec::new();
    for message in selected.items {
        if let Some((conversation, call)) = POST_ORIGINS.get(ctx, &message)? {
            let key = (conversation, call);
            let turn = POST_TURNS.get(ctx, &key)?;
            let (bound, current) = match THREADS.get(ctx, &conversation)? {
                Some(row) => {
                    let agents_current = match currents.get(&row.agent) {
                        Some(known) => *known,
                        None => {
                            let found = current(ctx, row.agent)?.map(|row| row.id);
                            currents.insert(row.agent, found);
                            found
                        }
                    };
                    (binding(ctx, &row)?, agents_current == Some(conversation))
                }
                None => (None, false),
            };
            let facts = PostFacts {
                message,
                conversation,
                bound,
                current,
                topic: sight.topic(conversation)?,
                turn,
            };
            let thinking = POST_THINKING.get(ctx, &key)?;
            items.push(PostDetails { facts, thinking });
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}
