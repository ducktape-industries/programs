//! The conversation and turn behind a post, and what its readers can see of them.
pub(crate) use harness_contract::{PostDetails, PostFacts, PostTurn};
use program::{Error, ExecCtx, QueryCtx};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use crate::conversations::{binding_of, is_current};
use crate::sight::Sight;
use crate::state::{CALL_POSITIONS, FRAMES, PARTIALS, POST_ORIGINS, POST_THINKING, POST_TURNS};
use crate::threads::lasting;
use crate::tools::Tool;
use crate::tools::gather::Gather;
use crate::{Body, PageRequest, PageResponse, Place, Said};

pub(crate) struct Position {
    frame: (u64, u64),
    index: u64,
}

impl Position {
    pub(crate) fn of_call(ctx: &QueryCtx, call: &(u64, String)) -> Result<Option<Self>, Error> {
        let at = CALL_POSITIONS.get(ctx, call)?;
        Ok(at.map(|(frame, index)| Self {
            frame: (call.0, frame),
            index,
        }))
    }

    fn of_post(ctx: &QueryCtx, message: &String) -> Result<Option<Self>, Error> {
        let Some(call) = POST_ORIGINS.get(ctx, message)? else {
            return Ok(None);
        };
        Self::of_call(ctx, &call)
    }

    pub(crate) fn follows(&self, ctx: &QueryCtx, message: &String) -> Result<bool, Error> {
        let Some(previous) = Self::of_post(ctx, message)? else {
            return Ok(false);
        };
        if self.frame != previous.frame {
            return Ok(false);
        }
        match self.index.checked_sub(previous.index) {
            None => return Ok(false),
            Some(0) => return Ok(true),
            _ => {}
        }
        let said = match FRAMES.get(ctx, &self.frame)?.map(|frame| frame.body) {
            Some(Body::Turn { said, .. }) => said,
            Some(_) => return Ok(false),
            None => match PARTIALS.get(ctx, &self.frame.0)? {
                Some(reply) => reply.said,
                None => return Ok(false),
            },
        };
        let (Ok(start), Ok(end)) = (usize::try_from(previous.index), usize::try_from(self.index))
        else {
            return Ok(false);
        };
        let Some([sent_by, between @ ..]) = said.get(start..end) else {
            return Ok(false);
        };
        let gathered =
            matches!(sent_by, Said::ToolUse { name, .. } if name == <Gather as Tool>::NAME);
        let worked = between.iter().any(|block| {
            matches!(
                block,
                Said::ToolUse { .. } | Said::ServerToolUse { .. } | Said::ServerToolResult(_)
            )
        });
        Ok(!gathered && !worked)
    }
}

pub(crate) fn frame_of_post(ctx: &QueryCtx, message: &String) -> Result<Option<(u64, u64)>, Error> {
    Ok(Position::of_post(ctx, message)?.map(|at| at.frame))
}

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
