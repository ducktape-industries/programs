//! The wires harness speaks to a model, one module each, reached through one `match` on
//! [`Wire`] per step: the turn request's parts, the reply read back as a turn, each streamed
//! event folded into a [`Partial`], the model's context window, and a thread's summary. What
//! they read back is harness's own: a [`Reply`] of [`Said`] blocks, a [`Summary`] the wire
//! alone reads again.
pub(crate) mod anthropic;
pub(crate) mod harness;
pub(crate) mod heard;
pub(crate) mod notice;
use abi::role::halo::http::{Head, Response};
pub(crate) use harness_contract::summary_words;

pub(crate) use self::harness::Lanes;
use crate::pictures::{Look, Looks};
use crate::{Body, Flow, Frame, Partial, Role, Said, ServerTool, Stop, Thinking, Usage, Wire};

pub(crate) struct Header<'a> {
    pub name: &'a str,
    pub max_tokens: u32,
    pub thinking: Option<Thinking>,
    pub server_tools: &'a [ServerTool],
    pub system: &'a [String],
    pub tools: &'a [crate::ToolOffer],
    pub cache_key: &'a str,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Reply {
    pub model: String,
    pub said: Vec<Said>,
    pub stop: Stop,
    pub usage: Usage,
    pub stop_details: Option<String>,
}

pub(crate) const TOO_LARGE: u16 = 413;

pub(crate) enum Answered {
    Reply(Reply),
    Overflow,
    Pictures(String),
    Failed(String),
    TooLarge(String),
}

impl Answered {
    // the tools the reply calls
    pub fn tools(&self) -> Vec<&str> {
        let Answered::Reply(reply) = self else {
            return Vec::new();
        };
        let called = reply.said.iter().filter_map(|said| match said {
            crate::Said::ToolUse { name, .. } => Some(name.as_str()),
            _ => None,
        });
        called.collect()
    }
}

pub(crate) struct Summary {
    pub block: String,
    pub tokens: u64,
    pub model: Option<String>,
    pub usage: Option<crate::Usage>,
}

pub(crate) enum Summarized {
    Summary(Summary),
    Overflow,
    Pictures(String),
    Refused(String),
    Failed(String),
    TooLarge(String),
}

pub(crate) struct Learned {
    pub window: Option<u64>,
}

// the opening of a request in the parts it is kept in, one text when joined
pub(crate) fn header(wire: Wire, header: &Header) -> Vec<String> {
    match wire {
        Wire::AnthropicMessages => vec![anthropic::header(header)],
        Wire::Harness | Wire::Adapted => harness::header(header),
    }
}

pub(crate) fn message(
    wire: Wire,
    role: Role,
    frames: &[Frame],
    beside: &Beside,
    lanes: &Lanes,
    first: bool,
    last: bool,
) -> String {
    match wire {
        Wire::AnthropicMessages => anthropic::message(role, frames, beside, first, last),
        Wire::Harness | Wire::Adapted => harness::message(role, frames, beside, lanes, first),
    }
}

pub(crate) fn returned(result: &Body, looks: &[Look]) -> Option<String> {
    harness::returned(result, looks)
}

pub(crate) type Questions = std::collections::BTreeMap<String, String>;

// What a message says beside its frames' own words: what each frame shows, by its seq, and what
// each call was asked whose result came after its turn, by the call's id.
#[derive(Default)]
pub(crate) struct Beside {
    pub looks: Looks,
    pub questions: Questions,
}

impl Beside {
    fn asked(&self, call: &str) -> &str {
        self.questions.get(call).map_or("", String::as_str)
    }

    fn looks(&self, frame: &Frame) -> &[Look] {
        self.looks.get(&frame.seq).map_or(&[], Vec::as_slice)
    }
}

pub(crate) fn answers(block: &str) -> Option<String> {
    Wire::ALL.iter().find_map(|wire| match wire {
        Wire::AnthropicMessages | Wire::Harness | Wire::Adapted => anthropic::answers(block),
    })
}

// whether the model takes one image of `size` bytes, else why not
pub(crate) fn image_size(wire: Wire, size: u64) -> Result<(), String> {
    match wire {
        Wire::AnthropicMessages | Wire::Harness | Wire::Adapted => anthropic::image_size(size),
    }
}

pub(crate) fn image_side(wire: Wire, width: u32, height: u32) -> Result<(), String> {
    match wire {
        Wire::AnthropicMessages | Wire::Harness | Wire::Adapted => {
            anthropic::image_side(width, height)
        }
    }
}

pub(crate) fn longest_image_side_taken(wire: Wire) -> u32 {
    match wire {
        Wire::AnthropicMessages | Wire::Harness | Wire::Adapted => anthropic::IMAGE_SIDE,
    }
}

pub(crate) fn longest_image_side_any_wire_looks_at() -> u32 {
    [Wire::AnthropicMessages, Wire::Harness, Wire::Adapted]
        .into_iter()
        .map(longest_image_side_looked_at)
        .fold(0, u32::max)
}

pub(crate) fn longest_image_side_looked_at(wire: Wire) -> u32 {
    match wire {
        Wire::AnthropicMessages | Wire::Harness | Wire::Adapted => {
            anthropic::LONGEST_IMAGE_SIDE_LOOKED_AT
        }
    }
}

pub(crate) fn close(wire: Wire, target: &model_wire::Target) -> String {
    match wire {
        Wire::AnthropicMessages => anthropic::CLOSE.to_owned(),
        Wire::Harness | Wire::Adapted => harness::close(target),
    }
}

pub(crate) fn summarize(wire: Wire, target: &model_wire::Target) -> String {
    match wire {
        Wire::AnthropicMessages => anthropic::SUMMARIZE.to_owned(),
        Wire::Harness | Wire::Adapted => harness::close(target),
    }
}

pub(crate) fn summarize_with_instruction(
    wire: Wire,
    target: &model_wire::Target,
    instruction: &str,
) -> String {
    match wire {
        Wire::AnthropicMessages => anthropic::summarize(instruction),
        Wire::Harness | Wire::Adapted => harness::summarize(target, instruction),
    }
}

pub(crate) fn summary(
    wire: Wire,
    written: Wire,
    block: &str,
    text: &str,
    by: Option<(String, Option<String>)>,
) -> String {
    match (wire, written) {
        (Wire::AnthropicMessages, Wire::AnthropicMessages) => anthropic::summary_message(block),
        (Wire::AnthropicMessages, Wire::Harness | Wire::Adapted) => anthropic::summary_text(text),
        (Wire::Harness | Wire::Adapted, Wire::AnthropicMessages) => {
            let lane = model_wire::Lane::of(anthropic::PROVIDER, "");
            harness::summary_message(lane, text, Some(block.to_owned()))
        }
        (Wire::Harness | Wire::Adapted, Wire::Harness | Wire::Adapted) => {
            harness::own_summary(block, by)
        }
    }
}

pub(crate) fn turn_head(wire: Wire) -> Head {
    match wire {
        Wire::AnthropicMessages => anthropic::messages_head(),
        Wire::Harness | Wire::Adapted => harness::turn_head(),
    }
}

pub(crate) fn summary_head(wire: Wire) -> Head {
    match wire {
        Wire::AnthropicMessages => anthropic::messages_head(),
        Wire::Harness | Wire::Adapted => harness::summary_head(),
    }
}

pub(crate) fn model_head(wire: Wire, name: &str) -> Head {
    match wire {
        Wire::AnthropicMessages => anthropic::messages_model(name),
        Wire::Harness | Wire::Adapted => harness::harness_model(name),
    }
}

pub(crate) fn forming(
    wire: Wire,
    forming: &model_wire::forming::Forming,
) -> Option<(String, String)> {
    match wire {
        Wire::AnthropicMessages => None,
        Wire::Harness | Wire::Adapted => Some(forming.header()),
    }
}

pub(crate) fn answered(wire: Wire, response: &Response) -> Answered {
    match wire {
        Wire::AnthropicMessages => anthropic::answered(response),
        Wire::Harness | Wire::Adapted => harness::answered(response),
    }
}

// a turn's answer delivered whole, its stream's events in its body
pub(crate) fn whole(wire: Wire, response: &Response) -> Answered {
    match wire {
        Wire::AnthropicMessages => {
            if response.status != 200 {
                return anthropic::answered(response);
            }
            let mut partial = Partial::new(wire);
            let body = String::from_utf8_lossy(&response.body);
            for event in body.split("\n\n").filter(|event| !event.trim().is_empty()) {
                fold(&mut partial, event.as_bytes());
            }
            folded(partial)
        }
        Wire::Harness | Wire::Adapted => harness::whole_turn(response),
    }
}

pub(crate) fn summarized(wire: Wire, response: &Response) -> Summarized {
    match wire {
        Wire::AnthropicMessages => anthropic::summarized(response),
        Wire::Harness | Wire::Adapted => harness::summarized(response),
    }
}

pub(crate) fn learned(wire: Wire, response: &Response) -> Result<Learned, String> {
    match wire {
        Wire::AnthropicMessages => anthropic::window(response).map(|window| Learned { window }),
        Wire::Harness | Wire::Adapted => {
            harness::learned(response).map(|window| Learned { window })
        }
    }
}

pub(crate) fn fold(partial: &mut Partial, data: &[u8]) {
    match partial.wire {
        Wire::AnthropicMessages => {
            if let Some(data) = model_wire::event_data(data) {
                anthropic::fold(partial, &data);
            }
        }
        Wire::Harness | Wire::Adapted => {
            if let Some(data) = model_wire::event_data(data) {
                harness::fold(partial, &data);
            }
        }
    }
}

pub(crate) fn last_pass(wire: Wire, data: &[u8]) -> Option<u64> {
    match wire {
        Wire::AnthropicMessages => anthropic::last_pass(&model_wire::event_data(data)?),
        Wire::Harness | Wire::Adapted => harness::last_pass(&model_wire::event_data(data)?),
    }
}

pub(crate) fn stop_details(wire: Wire, data: &[u8]) -> Option<String> {
    match wire {
        Wire::AnthropicMessages => anthropic::stop_details(&model_wire::event_data(data)?),
        Wire::Harness | Wire::Adapted => harness::stop_details(&model_wire::event_data(data)?),
    }
}

pub(crate) fn folded(partial: Partial) -> Answered {
    match partial.flow {
        Flow::Ended => Answered::Reply(Reply {
            model: partial.model,
            said: partial.said,
            stop: partial.stop.unwrap_or(Stop::EndTurn),
            usage: partial.usage,
            stop_details: None,
        }),
        Flow::Overflowed => Answered::Overflow,
        Flow::Open => Answered::Failed(format!(
            "the model's reply ended after {} events, before the model finished it",
            partial.next_seq
        )),
        Flow::Broken { reason } => {
            Answered::Failed(format!("the model's streamed reply broke: {reason}"))
        }
        Flow::Failed { text } => Answered::Failed(text),
        Flow::Pictures { text } => Answered::Pictures(text),
    }
}

#[cfg(test)]
pub(crate) mod tests;
