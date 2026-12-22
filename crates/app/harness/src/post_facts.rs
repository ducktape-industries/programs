//! Recorded public diagnostics for successful chat posts, with where each post's conversation is.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use program::{Error, ExecCtx, QueryCtx};
use store::KeyCodec;

use crate::conversations::{binding, current};
use crate::state::{
    BOUND, BY_AGENT, POST_ORIGINS, POST_THINKING, POST_TURNS, THREADS, TOPICS, Written,
};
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostDetails {
    pub facts: PostFacts,
    pub thinking: Option<crate::Thinking>,
}

/// What a block's keys may have moved of `PostFacts`: the posts whose origin it noted, the
/// conversations whose row, topic, turn or external mark it wrote, the agents whose current
/// conversation it may have moved, and whether it wrote a binding, which moves any post's place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FactsWritten {
    pub messages: BTreeSet<String>,
    pub conversations: BTreeSet<u64>,
    pub agents: BTreeSet<AccountNumber>,
    pub bound: bool,
}

pub fn post_facts_written<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> FactsWritten {
    let origins = POST_ORIGINS.key(&());
    let of_conversation = [POST_TURNS.key(&()), crate::external::EXTERNAL.key(&())];
    let by_agent = BY_AGENT.key(&());
    let bound = BOUND.key(&());
    let mut written = FactsWritten::default();
    for key in keys {
        let conversation_row =
            (of_conversation.iter()).find_map(|table| key.strip_prefix(table.as_slice()));
        if let Some(mut rest) = key.strip_prefix(origins.as_slice()) {
            written.messages.extend(String::decode_key(&mut rest));
        } else if let Some(mut rest) = conversation_row {
            written.conversations.extend(u64::decode_key(&mut rest));
        } else if let Some(mut rest) = key.strip_prefix(by_agent.as_slice()) {
            written.agents.extend(u64::decode_key(&mut rest));
        } else if key.starts_with(&bound) {
            written.bound = true;
        } else {
            match crate::state::written(key) {
                Some(Written::Thread(thread) | Written::Topic(thread)) => {
                    written.conversations.insert(thread);
                }
                Some(
                    Written::Agent(agent)
                    | Written::Heard(agent)
                    | Written::Listed(agent)
                    | Written::Bound(agent),
                ) => {
                    written.agents.insert(agent);
                }
                _ => {}
            }
        }
    }
    written
}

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

pub(crate) fn read<T>(
    ctx: &QueryCtx,
    messages: Vec<String>,
    page: &PageRequest,
    project: impl Fn(PostFacts, &(u64, String)) -> Result<T, Error>,
) -> Result<PageResponse<T>, Error> {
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
                topic: TOPICS.get(ctx, &conversation)?,
                turn,
            };
            items.push(project(facts, &key)?);
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}
