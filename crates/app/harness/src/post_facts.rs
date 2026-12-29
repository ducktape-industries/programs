//! Recorded public diagnostics for successful chat posts, with where each post's conversation is.
pub(crate) use harness_contract::{PostDetails, PostFacts, PostTurn};
use program::{Error, ExecCtx, QueryCtx};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use crate::conversations::{binding_of, is_current};

use crate::sight::Sight;
use crate::state::{POST_ORIGINS, POST_THINKING, POST_TURNS};
use crate::threads::lasting;
use crate::{PageRequest, PageResponse, Place};

pub(crate) fn recorded(
    ctx: &ExecCtx,
    thread: u64,
    calls: &[&str],
    thinking: Option<crate::Thinking>,
    turn: &PostTurn,
) {
    for call in calls {
        let key = (thread, (*call).to_owned());
        if !POST_TURNS.has(ctx, &key) {
            POST_TURNS.put(ctx, &key, turn);
            if let Some(level) = thinking {
                POST_THINKING.put(ctx, &key, &level);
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
    let mut conversations = BTreeMap::new();
    let mut items = Vec::new();
    for message in selected.items {
        if let Some((conversation, call)) = POST_ORIGINS.get(ctx, &message)? {
            let key = (conversation, call);
            let made_in = match conversations.entry(conversation) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(MadeIn::read(ctx, sight, conversation)?),
            };
            let facts = PostFacts {
                message,
                conversation,
                bound: made_in.bound.clone(),
                current: made_in.is_current,
                topic: made_in.topic.clone(),
                turn: POST_TURNS.get(ctx, &key)?,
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

/// What the posts of one conversation share.
struct MadeIn {
    bound: Option<Place>,
    is_current: bool,
    topic: Option<String>,
}

impl MadeIn {
    fn read(ctx: &QueryCtx, sight: &Sight, conversation: u64) -> Result<MadeIn, Error> {
        let topic = sight.topic(conversation)?;
        Ok(match lasting(ctx, conversation)? {
            Some(one) => MadeIn {
                bound: binding_of(ctx, &one)?,
                is_current: is_current(ctx, &one)?,
                topic,
            },
            None => MadeIn {
                bound: None,
                is_current: false,
                topic,
            },
        })
    }
}
