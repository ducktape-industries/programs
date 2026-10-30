//! Recorded public diagnostics for successful chat posts, with where each post's conversation is.
use std::collections::BTreeMap;

use abi::role::identity::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};

use crate::conversations::{binding, current};
use crate::state::{POST_ORIGINS, POST_TURNS, THREADS, TOPICS};
use crate::{Context, PageRequest, PageResponse, Place, Said, Usage};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostTurn {
    pub model: String,
    pub usage: Usage,
    pub context: Context,
    pub window: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostFacts {
    pub message: String,
    pub conversation: u64,
    pub bound: Option<Place>,
    pub current: bool,
    pub topic: Option<String>,
    pub turn: Option<PostTurn>,
}

pub(crate) fn recorded(ctx: &ExecCtx, thread: u64, said: &[Said], turn: &PostTurn) {
    for item in said {
        if let Said::ToolUse { id, .. } = item {
            let key = (thread, id.clone());
            if !POST_TURNS.has(ctx, &key) {
                POST_TURNS.put(ctx, &key, turn);
            }
        }
    }
}

pub(crate) fn read(
    ctx: &QueryCtx,
    messages: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<PostFacts>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&messages))?;
    let selected = listing.slice(&messages)?;
    let mut currents: BTreeMap<AccountNumber, Option<u64>> = BTreeMap::new();
    let mut items = Vec::new();
    for message in selected.items {
        if let Some((conversation, call)) = POST_ORIGINS.get(ctx, &message)? {
            let turn = POST_TURNS.get(ctx, &(conversation, call))?;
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
            items.push(PostFacts {
                message,
                conversation,
                bound,
                current,
                topic: TOPICS.get(ctx, &conversation)?,
                turn,
            });
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}
