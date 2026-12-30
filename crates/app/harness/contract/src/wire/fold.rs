//! A turn's events folded into the reply they form, as harness keeps it and as whoever hears them
//! live draws it.
use model_wire::{Block, Class, Event, Failure, Reply, Stop as Stopped, Usage};

use crate::{Flow, Forming, Partial, Said};

/// A tool call's input as its reader takes it, given the tool's name and what the model wrote.
pub type ReadInput = fn(&str, String) -> String;

pub fn fold(partial: &mut Partial, event: Event, read: ReadInput) {
    match event {
        Event::Block { index, block } => opened(partial, index, block, read),
        Event::Delta { index, text } => grew(partial, index, &text),
        Event::End { index } => ended(partial, index, read),
        Event::Reply(reply) => took(partial, reply, read),
        Event::Over(over) => closed(partial, over.model, over.stop, over.usage),
        Event::Had { .. } | Event::UnderWay { .. } | Event::Unknown => {}
        Event::Failed(failure) => partial.flow = stopped(failure),
    }
}

fn stopped(failure: Failure) -> Flow {
    match failure.class {
        Class::Overflow => Flow::Overflowed,
        Class::Wire => Flow::Broken {
            reason: failure.message,
        },
        Class::Dropped
        | Class::Provider
        | Class::Overloaded
        | Class::Limited
        | Class::Refused
        | Class::Unknown => Flow::Failed {
            text: failure.message,
        },
        Class::Pictures => Flow::Pictures {
            text: failure.message,
        },
    }
}

fn took(partial: &mut Partial, reply: Reply, read: ReadInput) {
    partial.said = reply
        .said
        .into_iter()
        .filter_map(|block| said(block, read))
        .collect();
    let Reply {
        model, stop, usage, ..
    } = reply;
    closed(partial, model, stop, usage);
}

fn closed(partial: &mut Partial, model: String, stopped: Stopped, usage: Usage) {
    partial.model = model;
    partial.forming = Forming::Nothing;
    partial.stop = Some(stop(stopped));
    partial.usage = crate::Usage {
        input: usage.input,
        output: usage.output,
        cache_read: usage.cache_read,
        cache_write: usage.cache_write,
    };
    partial.flow = Flow::Ended;
}

pub(crate) fn said(block: Block, read: ReadInput) -> Option<Said> {
    match block {
        Block::Text { text, citations } if citations.is_empty() => Some(Said::Text(text)),
        Block::Text { text, citations } => Some(Said::Cited { text, citations }),
        Block::Reasoning { text, sealed } => Some(Said::Thinking {
            text,
            signature: sealed.unwrap_or_default(),
        }),
        Block::Redacted { sealed } => Some(Said::RedactedThinking(sealed)),
        Block::ToolUse { id, name, input } => {
            let input = read(&name, input);
            Some(Said::ToolUse { id, name, input })
        }
        Block::ServerToolUse { id, name, input } => Some(Said::ServerToolUse { id, name, input }),
        Block::ServerToolResult { sealed } => Some(Said::ServerToolResult(sealed)),
        Block::Summary { .. }
        | Block::Image { .. }
        | Block::Kept { .. }
        | Block::Undrawn { .. }
        | Block::Unknown => None,
    }
}

fn stop(stop: model_wire::Stop) -> crate::Stop {
    match stop {
        model_wire::Stop::EndTurn | model_wire::Stop::Unknown => crate::Stop::EndTurn,
        model_wire::Stop::ToolUse => crate::Stop::ToolUse,
        model_wire::Stop::MaxTokens => crate::Stop::MaxTokens,
        model_wire::Stop::StopSequence => crate::Stop::StopSequence,
        model_wire::Stop::Pause => crate::Stop::Pause,
        model_wire::Stop::Refusal => crate::Stop::Refusal,
    }
}

enum Place {
    Kept,
    Skipped,
    NotForming,
}

fn place(forming: Forming, index: u64) -> Place {
    match forming {
        Forming::Kept { index: at } if at == index => Place::Kept,
        Forming::Skipped { index: at } if at == index => Place::Skipped,
        Forming::Nothing | Forming::Kept { .. } | Forming::Skipped { .. } => Place::NotForming,
    }
}

fn opened(partial: &mut Partial, index: u64, block: Block, read: ReadInput) {
    let kept = partial.said.len() as u64;
    if index < kept {
        let reason = format!("block {index} opened after {kept} blocks were said");
        return broken(partial, reason);
    }
    partial.forming = match said(block, read) {
        Some(said) => {
            partial.said.push(said);
            Forming::Kept { index }
        }
        None => Forming::Skipped { index },
    };
}

fn grew(partial: &mut Partial, index: u64, piece: &str) {
    match place(partial.forming, index) {
        Place::Kept => {}
        Place::Skipped => return,
        Place::NotForming => {
            let reason = format!("a delta for block {index}, which is not the block forming");
            return broken(partial, reason);
        }
    }
    let grown = match partial.said.last_mut() {
        Some(
            Said::Text(text)
            | Said::Cited { text, .. }
            | Said::Thinking { text, .. }
            | Said::ToolUse { input: text, .. }
            | Said::ServerToolUse { input: text, .. },
        ) => text,
        Some(Said::RedactedThinking(_) | Said::ServerToolResult(_)) | None => {
            let reason = format!("a delta for block {index}, which it does not fit");
            return broken(partial, reason);
        }
    };
    grown.push_str(piece);
}

fn ended(partial: &mut Partial, index: u64, read: ReadInput) {
    match place(partial.forming, index) {
        Place::Kept => partial.forming = Forming::Nothing,
        Place::Skipped => return partial.forming = Forming::Nothing,
        Place::NotForming => {
            let reason = format!("block {index} ended, which is not the block forming");
            return broken(partial, reason);
        }
    }
    if let Some(Said::ToolUse { name, input, .. }) = partial.said.last_mut() {
        let written = match input.is_empty() {
            true => "{}".to_owned(),
            false => std::mem::take(input),
        };
        *input = read(name, written);
    }
}

fn broken(partial: &mut Partial, reason: String) {
    partial.flow = Flow::Broken { reason };
}
