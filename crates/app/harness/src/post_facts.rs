//! Recorded public diagnostics for successful chat posts.
use crate::state::{POST_ORIGINS, POST_TURNS};
use crate::{Context, PageRequest, PageResponse, Said, Usage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};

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
    let mut items = Vec::new();
    for message in selected.items {
        if let Some((conversation, call)) = POST_ORIGINS.get(ctx, &message)? {
            let turn = POST_TURNS.get(ctx, &(conversation, call))?;
            items.push(PostFacts {
                message,
                conversation,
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
