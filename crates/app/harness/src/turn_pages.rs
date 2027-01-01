//! A whole turn may go on for hundreds of steps, and one run takes in only so much. So it is written down
//! while it goes on: once its reply is over a page, all before the step it is at is a frame that pauses
//! there, as if its agent had been asked reply by reply, and the reply goes on with the rest.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeSet;
use store::Map;

use crate::agents::thread;
use crate::state::{FRAMES, LIVE, THREADS};
use crate::unsettled::Stretch;
use crate::{Asking, Body, Said, replies, whole_turns, wire};

const PAGE_BLOCKS: usize = 50;
const PAGE_BYTES: usize = 64 * 1024;

/// What stands in frames of a turn that goes on: its blocks, its newest words, the posts of its answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Before {
    pub(crate) blocks: u64,
    newest_words: Option<u64>,
    pub(crate) posts: Vec<String>,
}

pub(crate) const BEFORE: Map<u64, Before> = Map::new("whole-turns-before/");

pub(crate) fn before(ctx: &QueryCtx, id: u64) -> Result<Before, Error> {
    Ok(BEFORE.get(ctx, &id)?.unwrap_or_default())
}

pub(crate) fn keep_up(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if !whole_turns::asks(ctx, id) {
        return Ok(());
    }
    let mut thread = thread(ctx, id)?;
    let Asking::Asked { upto } = thread.asking else {
        return Ok(());
    };
    let Some(mut rest) = replies::read(ctx, id)? else {
        return Ok(());
    };
    let Some(end) = end_of_the_page(ctx, id, &rest.said)? else {
        return Ok(());
    };
    let behind = rest.said.split_off(end);
    let said = std::mem::replace(&mut rest.said, behind);
    let before = before(ctx, id)?;
    let posts = crate::light::posts_where_it_answers(ctx, &thread, before.posts, &said)?;
    let blocks = before.blocks + said.len() as u64;
    let has_words = crate::light::last_stretch(ctx, id, &said).is_some();
    let page = crate::turns::Page {
        upto,
        blocks_before: before.blocks,
        model: rest.model.clone(),
        said,
    };
    let frame = crate::turns::write_page(ctx, &mut thread, page)?;
    THREADS.put(ctx, &id, &thread);
    crate::calls::stand_in_the_next_frame(ctx, &thread, &rest.said)?;
    let before = Before {
        blocks,
        newest_words: match has_words {
            true => Some(frame),
            false => before.newest_words,
        },
        posts,
    };
    BEFORE.put(ctx, &id, &before);
    crate::unsettled::go_on_in_the_next_reply(ctx, id, end as u64)?;
    replies::go_on(ctx, id, &rest)
}

pub(crate) fn opens_a_step(said: &Said) -> bool {
    matches!(said, Said::ToolUse { .. } | Said::ServerToolUse { .. })
}

fn end_of_the_page(ctx: &QueryCtx, id: u64, said: &[Said]) -> Result<Option<usize>, Error> {
    let bytes: usize = said.iter().map(|said| replies::text(said).len()).sum();
    let pages = (said.len() / PAGE_BLOCKS).max(bytes / PAGE_BYTES);
    if pages == 0 {
        return Ok(None);
    }
    let mut own_steps_that_run = BTreeSet::new();
    let mut led_up_to_from = 0;
    let mut may_post_more = false;
    let mut between_steps = None;
    let mut at_any_step = None;
    for (at, said) in said.iter().enumerate() {
        let may_end_here = opens_a_step(said) && led_up_to_from > 0;
        if may_end_here {
            at_any_step = Some(led_up_to_from);
            let parts_nothing = own_steps_that_run.is_empty() && !may_post_more;
            if parts_nothing {
                between_steps = at_any_step;
            }
        }
        match said {
            Said::ToolUse { id: call, name, .. } => {
                if LIVE.index_of(ctx, id, call)?.is_none() {
                    break;
                }
                may_post_more = crate::post_input::posts(name);
            }
            Said::ServerToolUse { id: step, .. } => {
                own_steps_that_run.insert(step.clone());
                may_post_more = false;
            }
            Said::ServerToolResult(result) => {
                if let Some(step) = wire::answers(result) {
                    own_steps_that_run.remove(&step);
                }
            }
            Said::Text(_)
            | Said::Cited { .. }
            | Said::Thinking { .. }
            | Said::RedactedThinking(_) => continue,
        }
        led_up_to_from = at + 1;
    }
    let waited_long_enough = pages > 1;
    Ok(between_steps.or(at_any_step.filter(|_| waited_long_enough)))
}

pub(crate) fn words_before(ctx: &QueryCtx, id: u64) -> Result<Option<Stretch>, Error> {
    let Some(frame) = before(ctx, id)?.newest_words else {
        return Ok(None);
    };
    let page = FRAMES.get(ctx, &(id, frame))?;
    Ok(page.and_then(|page| match page.body {
        Body::Turn { said, .. } => crate::light::last_stretch(ctx, id, &said),
        _ => None,
    }))
}
