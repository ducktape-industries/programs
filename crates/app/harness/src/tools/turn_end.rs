//! What a turn does once a reply's calls are made. Read from the reply as it is recorded, and again
//! from the frame it left: whether its model is asked again at once, by what a call brings back, or
//! only by what is heard next.
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

use ::program::{AccountNumber, QueryCtx};
use serde_json::Value;

use super::{Answer, NAMES_ITS_TALK, SENDS_AN_OP, SETS_TOPIC, detached, file, known};
use crate::ToolOffer;
use crate::gathered::{GATHER, calls_of};
use crate::post_input::posts;

pub(crate) const ENDS_TURN: &str = "ends_turn";

pub(crate) fn ends_turn(tool: &str, input: &Value) -> Option<bool> {
    match goes_with_an_answer(tool) {
        true => Some(true),
        false => input.get(ENDS_TURN).filter(|_| is_asked(tool))?.as_bool(),
    }
}

/// Whether a call of it stands beside the text that answers: the turn ends on that text all the same.
pub(crate) fn goes_with_an_answer(tool: &str) -> bool {
    tool == NAMES_ITS_TALK
}

fn is_asked(tool: &str) -> bool {
    posts(tool) || [SETS_TOPIC, SENDS_AN_OP].contains(&tool)
}

pub(crate) fn within_a_whole_turn(offer: &mut ToolOffer, rooms: &str) {
    if posts(&offer.name) {
        offer.description = super::taught(super::post::IN_WHOLE_TURNS, rooms);
    }
    if !is_asked(&offer.name) {
        return;
    }
    let Ok(mut schema) = serde_json::from_str::<Value>(&offer.schema) else {
        return;
    };
    if let Some(fields) = schema["properties"].as_object_mut() {
        fields.remove(ENDS_TURN);
        if let Some(owed) = fields.get_mut("owed") {
            owed["description"] = Value::from(
                "The owed=<n> numbers answered by this post in another thread or place. Never give \
                 those answered by your final text: harness closes them for you. An op that posts \
                 nothing closes none.",
            );
        }
    }
    if let Some(required) = schema["required"].as_array_mut() {
        required.retain(|field| field != ENDS_TURN);
    }
    offer.schema = schema.to_string();
}

/// What a call of each of an agent's tools answers the turn that makes it.
pub(crate) struct ByTool<'a> {
    ctx: &'a QueryCtx,
    agent: AccountNumber,
    kept: OnceCell<file::Kept>,
    answers: RefCell<BTreeMap<String, Answer>>,
}

impl<'a> ByTool<'a> {
    pub fn of(ctx: &'a QueryCtx, agent: AccountNumber) -> ByTool<'a> {
        ByTool {
            ctx,
            agent,
            kept: OnceCell::new(),
            answers: RefCell::default(),
        }
    }

    pub fn answer(&self, tool: &str) -> Answer {
        let mut answers = self.answers.borrow_mut();
        *answers.entry(tool.to_owned()).or_insert_with(|| {
            let kept = || (self.kept).get_or_init(|| file::Kept::of(self.ctx, self.agent));
            let known = known(self.ctx, self.agent, kept, tool);
            known.map_or(Answer::Result, |tool| tool.answer())
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum After {
    /// Nothing comes back, and the last call to say whether the turn ends did not end it.
    AskedAtOnce,
    /// A call brings an answer back, which asks.
    AskedByAnAnswer,
    Ended,
}

/// Whether the last call to say whether the turn ends says that it does.
pub(crate) fn says_it_ends<'a>(calls: impl IntoIterator<Item = (&'a str, &'a Value)>) -> bool {
    let words = calls.into_iter();
    let words = words.filter_map(|(tool, input)| last_word_of(tool, input));
    words.last() == Some(true)
}

pub(crate) fn after<'a>(
    calls: impl IntoIterator<Item = (&'a str, &'a Value)> + Clone,
    answer: &mut dyn FnMut(&str) -> Answer,
) -> After {
    let answers = calls.clone().into_iter();
    let answers = answers.map(|(tool, input)| brings(tool, input, answer));
    let answers: Vec<Answer> = answers.collect();
    if answers.contains(&Answer::Result) {
        return After::AskedByAnAnswer;
    }
    let ended = answers.is_empty() || says_it_ends(calls);
    let something_comes_later = answers.contains(&Answer::Started);
    match ended || something_comes_later {
        true => After::Ended,
        false => After::AskedAtOnce,
    }
}

fn last_word_of(tool: &str, input: &Value) -> Option<bool> {
    match tool {
        GATHER => calls_of(input)
            .filter_map(|(tool, input)| last_word_of(tool, input))
            .last(),
        _ => ends_turn(tool, input),
    }
}

fn brings(tool: &str, input: &Value, answer: &mut dyn FnMut(&str) -> Answer) -> Answer {
    let of_the_tool = match tool {
        GATHER => gathered(input, answer),
        _ => answer(tool),
    };
    match of_the_tool {
        Answer::Started if detached(input) => Answer::Result,
        Answer::Result if ends_turn(tool, input) == Some(true) => Answer::Nil,
        of_the_tool => of_the_tool,
    }
}

/// A gather answers with what came of all it holds, a stream's end too, unless the turn ends with each
/// of its calls.
fn gathered(input: &Value, answer: &mut dyn FnMut(&str) -> Answer) -> Answer {
    let mut held = calls_of(input).peekable();
    let holds_some = held.peek().is_some();
    let ends_with_each = held.all(|(tool, input)| {
        ends_turn(tool, input) == Some(true) && brings(tool, input, answer) == Answer::Nil
    });
    match holds_some && ends_with_each {
        true => Answer::Nil,
        false => Answer::Result,
    }
}

pub(crate) fn says_only_that_it_applied(answer: &Value) -> bool {
    let Some(fields) = answer.as_object() else {
        return false;
    };
    fields.iter().all(|(key, said)| match key.as_str() {
        "ok" => *said == Value::Bool(true),
        "returned" => said.is_null(),
        _ => false,
    })
}
