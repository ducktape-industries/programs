//! A branch: a conversation forked from an agent's canonical one to answer one chat thread, whose
//! closing words after each answer it finishes reach the canonical one as a single input.
use ::program::{Error, ExecCtx, Principal, QueryCtx};

use crate::Place;
use store::Map;

use crate::conversations::{binding, current};
use crate::state::THREADS;
use crate::{Body, Said, ThreadRow};

pub(crate) const BRANCHES: Map<u64, u64> = Map::new("branches/");

pub(crate) fn opened(ctx: &ExecCtx, branch: u64, canonical: u64) {
    BRANCHES.put(ctx, &branch, &canonical);
}

pub(crate) fn canonical_of(ctx: &QueryCtx, branch: u64) -> Result<Option<u64>, Error> {
    BRANCHES.get(ctx, &branch)
}

pub(crate) fn begun(
    ctx: &ExecCtx,
    branch: &mut ThreadRow,
    canonical: u64,
    place: &Place,
) -> Result<(), Error> {
    let note = note(branch, canonical, place);
    crate::turns::say(ctx, branch, note)
}

pub(crate) fn summarized(ctx: &ExecCtx, branch: &mut ThreadRow) -> Result<(), Error> {
    let Some(canonical) = canonical_of(ctx, branch.id)? else {
        return Ok(());
    };
    let Some(place) = binding(ctx, branch)? else {
        return Ok(());
    };
    let note = note(branch, canonical, &place);
    crate::turns::append(ctx, branch, note)?;
    for also in crate::conversations::also(ctx, branch.id)? {
        crate::turns::append(ctx, branch, also_note(branch, &also))?;
    }
    Ok(())
}

pub(crate) fn also_bound(
    ctx: &ExecCtx,
    branch: &mut ThreadRow,
    place: &Place,
) -> Result<(), Error> {
    let note = also_note(branch, place);
    crate::turns::say(ctx, branch, note)
}

fn also_note(branch: &ThreadRow, place: &Place) -> Body {
    let answer = match place {
        Place::Thread { channel, root } => {
            format!("chat_post to channel {channel}, with reply_to {root}")
        }
        Place::Channel { channel } => {
            format!("chat_post to channel {channel}, with reply_to for a message's thread")
        }
    };
    let text = format!(
        "This conversation, {id}, is also bound to {words}: every message from there arrives \
         here too. Answer it there: {answer}.",
        id = branch.id,
        words = place.words(),
    );
    let author = Principal::Account(branch.agent);
    Body::Light { author, text }
}

fn note(branch: &ThreadRow, canonical: u64, place: &Place) -> Body {
    let answer = match place {
        Place::Thread { channel, root } => {
            format!("chat_post to channel {channel}, with reply_to {root}")
        }
        Place::Channel { channel } => format!("chat_post to channel {channel}"),
    };
    let text = format!(
        "This conversation, {id}, is a branch of your canonical conversation {canonical}: \
         it began from that conversation's context and answers {words} alone, so your other threads don't wait on it. Only messages from there \
         arrive here, and a post of yours there from another of your conversations arrives here \
         too. Answer there: {answer}. When you finish an answer, end your turn with its \
         essentials for your canonical conversation, in a few lines: what was decided, what \
         changed (with links), what is left, and who waits on what. harness gives that closing \
         text to your canonical conversation as one input; end with no text when nothing \
         changed for it.",
        id = branch.id,
        words = place.words(),
    );
    let author = Principal::Account(branch.agent);
    Body::Light { author, text }
}

pub(crate) fn closing_words(said: &[Said]) -> String {
    let words: Vec<&str> = said
        .iter()
        .filter_map(|said| match said {
            Said::Text(text) | Said::Cited { text, .. } => Some(text.as_str()),
            Said::Thinking { .. }
            | Said::RedactedThinking(_)
            | Said::ToolUse { .. }
            | Said::ServerToolUse { .. }
            | Said::ServerToolResult(_) => None,
        })
        .collect();
    words.concat().trim().to_owned()
}

pub(crate) fn merged(ctx: &ExecCtx, branch: &ThreadRow, essentials: &str) -> Result<(), Error> {
    if essentials.is_empty() {
        return Ok(());
    }
    if !BRANCHES.has(ctx, &branch.id) {
        return Ok(());
    }
    let Some(mut canonical) = current(ctx, branch.agent)? else {
        return Ok(());
    };
    let place = match binding(ctx, branch)? {
        Some(place) => place.words(),
        None => branch.place.clone(),
    };
    let text = format!(
        "Your branch, conversation {id} bound to {place}, finished an answer. Its essentials:\n{essentials}",
        id = branch.id,
    );
    let body = Body::Light {
        author: Principal::Account(branch.agent),
        text,
    };
    crate::turns::say(ctx, &mut canonical, body)?;
    THREADS.put(ctx, &canonical.id, &canonical);
    Ok(())
}
