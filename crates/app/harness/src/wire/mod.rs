//! What harness asks a model in and what it reads back, on the one wire it speaks (`model-wire`): the
//! turn request's parts, the reply read back as a turn, each streamed event folded into a [`Partial`],
//! the model's context window, and a thread's summary. How any provider writes them is its adapter's.
pub(crate) mod harness;
pub(crate) mod heard;
pub(crate) mod notice;
pub(crate) use harness_contract::{harness_model as model_head, summary_head, summary_words};

pub(crate) use self::harness::{
    Lanes, answered, answers, close, header, learned, message, returned, summarize, summarized,
    turn_head, whole_turn as whole,
};
use crate::pictures::{Look, Looks};
use crate::{Flow, Frame, Partial, Said, ServerTool, Stop, Thinking, Usage, Wire};

/// The one provider asked before a conversation kept which one each of its replies came from.
pub(crate) const ASKED_BEFORE_LANES: &str = "anthropic";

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

pub(crate) type Questions = std::collections::BTreeMap<String, String>;

// What a message says beside its frames' own words: what each frame shows, by its seq, and what
// each call was asked whose result came after its turn, by the call's id.
#[derive(Default)]
pub(crate) struct Beside {
    pub looks: Looks,
    pub questions: Questions,
    /// The frames of an encrypted conversation that hold what others wrote (`talks::of_others`).
    pub of_others: std::collections::BTreeSet<u64>,
    /// Up to which frame the files of an encrypted conversation are left out (`talks::files_left_out`).
    pub files_left_out: Option<crate::pictures::Hidden>,
}

impl Beside {
    fn asked(&self, call: &str) -> &str {
        self.questions.get(call).map_or("", String::as_str)
    }

    fn looks(&self, frame: &Frame) -> &[Look] {
        self.looks.get(&frame.seq).map_or(&[], Vec::as_slice)
    }
}

/// A thread's summary as the message its next request opens with. One of before the harness wire goes as
/// its words, beside the block its own provider takes back.
pub(crate) fn summary(written: Wire, block: &str, by: Option<(String, Option<String>)>) -> String {
    match written {
        Wire::AnthropicMessages => {
            let lane = model_wire::Lane::of(ASKED_BEFORE_LANES, "");
            let words = summary_words(written, block);
            harness::summary_message(lane, &words, Some(block.to_owned()))
        }
        Wire::Harness | Wire::Adapted => harness::own_summary(block, by),
    }
}

pub(crate) fn fold(partial: &mut Partial, data: &[u8]) {
    if let Some(data) = model_wire::event_data(data) {
        harness::fold(partial, &data);
    }
}

pub(crate) fn last_pass(data: &[u8]) -> Option<u64> {
    harness::last_pass(&model_wire::event_data(data)?)
}

pub(crate) fn stop_details(data: &[u8]) -> Option<String> {
    harness::stop_details(&model_wire::event_data(data)?)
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
