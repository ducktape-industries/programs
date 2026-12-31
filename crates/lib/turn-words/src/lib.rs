//! Where the words of an encrypted talk stand in the harness wire, for the computer that puts them into a
//! request and takes them out of its answer: every text someone wrote or read, and all that a provider
//! issued to take back as it made it (a signature, a citation, a result of its own tool, a summary's
//! block). An adapter puts there whatever its provider wants again, whole items with their words among
//! them, so none of it is told apart here. Names, ids, counts and classes stay as they are, and nothing a
//! provider said of a failure goes on, since it may repeat what it was sent.
use serde::{Deserialize, Serialize};

use model_wire::{
    Block, Class, Event, Failure, Message, Reply, Request, Shown, Summarized, SummaryEvent,
    UserBlock,
};

#[cfg(test)]
mod tests;

/// What stands for a provider's own words, which may repeat what was said in the talk.
pub const UNSAID: &str = "the model's provider answered with an error";
const UNDRAWN: &str = "a picture is not kept in an encrypted talk";

type Change<'a> = &'a mut dyn FnMut(&str) -> String;
/// What stands in a text's place, or none where it is left out.
type Taken<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

/// What a text of an answer is: words said to whoever asked, which a notice may repeat, or what stands
/// beside them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Said,
    Beside,
}

/// What stands in the place of a text of an answer.
type Sealing<'a> = &'a mut dyn FnMut(Kind, &str) -> String;

fn changed(text: &mut String, change: Change<'_>) {
    if !text.is_empty() {
        *text = change(text);
    }
}

/// `block` with its words changed. What its provider issued beside them is `seal_issued`'s and
/// `open_issued`'s.
pub fn of_block(block: &mut Block, change: Change<'_>) {
    match block {
        Block::Text { text, citations: _ }
        | Block::Reasoning { text, sealed: _ }
        | Block::Summary { text, sealed: _ } => changed(text, change),
        Block::ToolUse {
            id: _,
            name: _,
            input,
        }
        | Block::ServerToolUse {
            id: _,
            name: _,
            input,
        } => changed(input, change),
        Block::Redacted { sealed: _ }
        | Block::ServerToolResult { sealed: _ }
        | Block::Image { .. }
        | Block::Kept { .. }
        | Block::Undrawn { .. }
        | Block::Unknown => {}
    }
}

/// A server tool's result in an encrypted talk: all of it encrypted but the use it answers.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SealedResult {
    tool_use_id: String,
    sealed: String,
}

#[derive(Deserialize)]
struct Answers {
    tool_use_id: String,
}

/// `result` sealed, so that whoever pairs it with its use reads that of it as before. One that names no
/// use is sealed whole.
fn sealed_result(result: &str, seal: Taken<'_>) -> Option<String> {
    let sealed = seal(result)?;
    let Ok(Answers { tool_use_id }) = serde_json::from_str(result) else {
        return Some(sealed);
    };
    let result = SealedResult {
        tool_use_id,
        sealed,
    };
    serde_json::to_string(&result).ok()
}

fn opened_result(result: &str, open: Taken<'_>) -> Option<String> {
    match serde_json::from_str::<SealedResult>(result) {
        Ok(result) => open(&result.sealed),
        Err(_) => open(result),
    }
}

/// `block` with each part its provider issued as `change` answers it, and without those it answers
/// none for. Whether there is still a block.
fn issued(
    block: &mut Block,
    change: Taken<'_>,
    of_result: fn(&str, Taken<'_>) -> Option<String>,
) -> bool {
    let whole = match block {
        Block::Text { text: _, citations } => {
            let cited = std::mem::take(citations);
            citations.extend(cited.iter().filter_map(|citation| change(citation)));
            return true;
        }
        Block::Reasoning { text: _, sealed } | Block::Summary { text: _, sealed } => {
            *sealed = sealed.take().and_then(|sealed| change(&sealed));
            return true;
        }
        Block::Redacted { sealed } => (change(sealed), sealed),
        Block::ServerToolResult { sealed } => (of_result(sealed, change), sealed),
        Block::ToolUse { .. }
        | Block::ServerToolUse { .. }
        | Block::Image { .. }
        | Block::Kept { .. }
        | Block::Undrawn { .. }
        | Block::Unknown => return true,
    };
    let (Some(taken), sealed) = whole else {
        return false;
    };
    *sealed = taken;
    true
}

/// `block` with all its provider issued sealed. A result stands beside the id of the use it answers,
/// which whoever pairs the two reads without a key.
pub fn seal_issued(block: &mut Block, seal: Change<'_>) {
    let mut sealed = |text: &str| match text.is_empty() {
        true => Some(String::new()),
        false => Some(seal(text)),
    };
    issued(block, &mut sealed, sealed_result);
}

/// `block` as its provider made it. A part `open` answers none for is left out, since its provider
/// refuses a request that gives it back as anything else. Whether there is still a block.
pub fn open_issued(block: &mut Block, open: Taken<'_>) -> bool {
    issued(block, open, opened_result)
}

pub fn of_user_block(block: &mut UserBlock, change: Change<'_>) {
    match block {
        UserBlock::Text { text } => changed(text, change),
        UserBlock::Result { content, .. } => {
            for shown in content {
                if let Shown::Text { text } = shown {
                    changed(text, change);
                }
            }
        }
        UserBlock::Image { .. } | UserBlock::Kept { .. } | UserBlock::Tools { .. } => {}
    }
}

/// `request` with the words of its messages changed: what its tokens say. What stands over them, the
/// system prompt and the tools, is said in the clear and stays as it is.
pub fn of_request(request: &mut Request, change: Change<'_>) {
    for message in &mut request.messages {
        match message {
            Message::User { blocks } => {
                for block in blocks {
                    of_user_block(block, change);
                }
            }
            Message::Assistant { blocks, .. } => {
                for said in blocks {
                    of_block(said, change);
                }
            }
        }
    }
}

fn answered(said: Block, open: &[String], seal: Sealing<'_>) -> Block {
    match said {
        Block::ToolUse { ref name, .. } if open.contains(name) => said,
        Block::Image { .. } | Block::Kept { .. } | Block::Undrawn { .. } => Block::Undrawn {
            class: Class::Refused,
            message: UNDRAWN.to_owned(),
        },
        mut said => {
            let kind = match said {
                Block::Text { .. } => Kind::Said,
                _ => Kind::Beside,
            };
            of_block(&mut said, &mut |text| seal(kind, text));
            seal_issued(&mut said, &mut |issued| seal(Kind::Beside, issued));
            said
        }
    }
}

/// `reply` sealed by `seal`, but for what it calls the tools named `open` with.
pub fn of_reply(reply: Reply, open: &[String], seal: Sealing<'_>) -> Reply {
    let Reply {
        model,
        lane,
        said,
        stop,
        usage,
        prompt,
        context,
        stop_details,
    } = reply;
    let said = said.into_iter().map(|said| answered(said, open, seal));
    Reply {
        said: said.collect(),
        stop_details: stop_details.map(|_| UNSAID.to_owned()),
        model,
        lane,
        stop,
        usage,
        prompt,
        context,
    }
}

pub fn of_failure(failure: Failure) -> Failure {
    Failure {
        message: UNSAID.to_owned(),
        ..failure
    }
}

/// What of an answer's events goes on: its end, whole, since a reply that came in pieces tells by
/// their lengths what each held. An answer that is all in its pieces (`Over`, `Had`, `UnderWay`) is a
/// whole turn's, and no encrypted talk is asked as one.
pub fn of_event(event: Event, open: &[String], seal: Sealing<'_>) -> Option<Event> {
    match event {
        Event::Reply(reply) => Some(Event::Reply(of_reply(reply, open, seal))),
        Event::Failed(failure) => Some(Event::Failed(of_failure(failure))),
        Event::Block { .. }
        | Event::Delta { .. }
        | Event::End { .. }
        | Event::Over(_)
        | Event::Had { .. }
        | Event::UnderWay { .. }
        | Event::Unknown => None,
    }
}

pub fn of_summary(event: SummaryEvent, seal: Sealing<'_>) -> SummaryEvent {
    match event {
        SummaryEvent::Summary(Summarized {
            text,
            sealed,
            lane,
            tokens,
            model,
            usage,
        }) => SummaryEvent::Summary(Summarized {
            text: seal(Kind::Beside, &text),
            sealed: sealed.map(|sealed| seal(Kind::Beside, &sealed)),
            lane,
            tokens,
            model,
            usage,
        }),
        SummaryEvent::Failed(failure) => SummaryEvent::Failed(of_failure(failure)),
        SummaryEvent::Unknown => SummaryEvent::Unknown,
    }
}

/// An answer that came whole and not as a stream's end, where a turn's or a summary's is a failure:
/// how it failed.
pub fn of_whole(body: &[u8]) -> Failure {
    let read = serde_json::from_slice::<Failure>(body);
    let said_nothing = |_| Failure::new(Class::Wire, UNSAID);
    of_failure(read.unwrap_or_else(said_nothing))
}
