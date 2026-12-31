//! What a talk's frames hold as its request tells them: which of them others wrote, in which nothing is
//! opened, and which hold files of the person's; and the agent's notes. Harness reads none of the words.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, Principal, QueryCtx, Range};
use harness_contract::sealed_talk::NOTES;
use messaging_trait::Resource;
use sealed_words::{has_files, length};

use super::TALKS;
use crate::agents::thread;
use crate::conversations::binding;
use crate::pictures::Hidden;
use crate::state::{FRAMES, HIDDEN};
use crate::turns::append;
use crate::{Body, Frame, HarnessNotice, HeardInput, ThreadRow, ToolOffer};

pub(crate) const TOO_MUCH: &str = "too large for you to take whole, so it is left out: ask for less of it, or say what is too large";
pub(super) const KEEP_NOTES: &str = "keep_notes";
const KEPT: &str = "kept";
const NO_TALK: &str = "this conversation keeps no notes";
const CLEARED: &str = "the person cleared your notes meanwhile: keep only what they still want kept, and ask where you don't know";

/// Whether the person said it in the talk itself. A notice somebody gave the agent there names no message.
fn is_said_by(
    ctx: &QueryCtx,
    (person, at): (&Principal, Option<&Resource>),
    items: &[HeardInput],
) -> Result<bool, Error> {
    let Some(at) = at else {
        return Ok(false);
    };
    for HeardInput { envelope, .. } in items {
        let said = &envelope.place.resource;
        let is_here = said == at || crate::place_names::resource(ctx, said.clone())? == *at;
        let is_theirs = envelope.author == *person && envelope.seq.is_some();
        let is_said_here = is_here && is_theirs;
        if !is_said_here {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Those of a talk's frames that hold what others wrote, which nothing in opens (`sealed_words::shut`):
/// a message heard from another place, what an act came to, a notice. Its own are what was said in it,
/// what was looked up for it, its notes and its summary. A turn's are its own but for what it called a
/// tool with in the clear.
pub(crate) fn of_others(ctx: &QueryCtx, id: u64, frames: &[Frame]) -> Result<BTreeSet<u64>, Error> {
    let mut of_others = BTreeSet::new();
    let Some(person) = super::person(ctx, id)? else {
        return Ok(of_others);
    };
    let person = Principal::Account(person);
    let at = binding(ctx, &thread(ctx, id)?)?.map(|place| place.resource());
    for frame in frames {
        let is_its_own = match &frame.body {
            Body::Heard { items } => is_said_by(ctx, (&person, at.as_ref()), items)?,
            Body::Result { call, .. } | Body::Arrived { call, .. } => {
                super::looked::was_looked_up(ctx, id, call)?
            }
            Body::Read { .. }
            | Body::Compaction { .. }
            | Body::Harness {
                notice: HarnessNotice::Notes { .. },
            } => true,
            _ => false,
        };
        if !is_its_own {
            of_others.insert(frame.seq);
        }
    }
    Ok(of_others)
}

/// The last frame past `after` in which the person of a talk attached files; none in what is no talk.
pub(crate) fn attached_after(ctx: &QueryCtx, id: u64, after: u64) -> Result<Option<u64>, Error> {
    if !super::is_talk(ctx, id) {
        return Ok(None);
    }
    let attaches = |body: &Body| match body {
        Body::Heard { items } => items.iter().any(|item| has_files(&item.envelope.text)),
        _ => false,
    };
    let past = Range::new(FRAMES.key(&(id, after + 1)), FRAMES.prefix_of(&id).end);
    let mut newest = None;
    for read in FRAMES.walk(ctx, past)?.frames() {
        let frame = read?;
        if attaches(&frame.body) {
            newest = Some(frame.seq);
        }
    }
    Ok(newest)
}

/// Up to which frame a talk's files are left out, and why; none in what is no talk.
pub(crate) fn files_left_out(ctx: &QueryCtx, id: u64) -> Result<Option<Hidden>, Error> {
    match super::is_talk(ctx, id) {
        true => HIDDEN.get(ctx, &id),
        false => Ok(None),
    }
}

/// Has the agent told its notes anew, since the frames it wrote them in are in its context no more.
pub(crate) fn tells_notes_anew(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let talk = TALKS.get(ctx, &id)?;
    let Some(mut talk) = talk.filter(|talk| talk.notes.is_some()) else {
        return Ok(());
    };
    talk.untold = true;
    TALKS.put(ctx, &id, &talk);
    Ok(())
}

pub(crate) fn tell_notes(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let talk = TALKS.get(ctx, &thread.id)?;
    let Some(mut talk) = talk.filter(|talk| talk.untold) else {
        return Ok(());
    };
    talk.untold = false;
    TALKS.put(ctx, &thread.id, &talk);
    let notice = HarnessNotice::Notes { text: talk.notes };
    append(ctx, thread, Body::Harness { notice })
}

pub(super) fn notes_offer() -> ToolOffer {
    let schema = serde_json::json!({
        "type": "object",
        "properties": {
            "text": {
                "type": "string",
                "description": "all your notes of this conversation as they are to stand from now on, in place of what they were",
            },
        },
        "required": ["text"],
    });
    ToolOffer {
        name: KEEP_NOTES.to_owned(),
        description: format!(
            "Keep your notes of this conversation, encrypted as the conversation is: one text that outlasts what a long conversation leaves out, for what they ask you to remember, such as a date, a name or a plan. Each call writes the whole text anew, so carry over what still holds. They read it and may clear it. At most {} KB.",
            NOTES / 1024
        ),
        schema: schema.to_string(),
    }
}

fn why_not_kept(ctx: &ExecCtx, id: u64, input: &str) -> Result<Option<String>, Error> {
    let Some(mut talk) = TALKS.get(ctx, &id)? else {
        return Ok(Some(NO_TALK.to_owned()));
    };
    if talk.untold {
        return Ok(Some(CLEARED.to_owned()));
    }
    let length = length(input);
    if length > NOTES {
        return Ok(Some(format!(
            "your notes are {length} bytes and hold at most {NOTES}: shorten them and keep them again"
        )));
    }
    talk.notes = Some(input.to_owned());
    TALKS.put(ctx, &id, &talk);
    Ok(None)
}

/// Keeps the notes a call writes, as its turn is recorded.
pub(super) fn kept(ctx: &ExecCtx, id: u64, call: &str, input: &str) -> Result<Body, Error> {
    let (call, tool) = (call.to_owned(), KEEP_NOTES.to_owned());
    Ok(match why_not_kept(ctx, id, input)? {
        Some(problem) => Body::Refused {
            call,
            tool,
            problem,
        },
        None => Body::Result {
            call,
            tool,
            text: KEPT.to_owned(),
            failed: false,
        },
    })
}
