//! An answer as it forms: what an agent says, thinks, does and calls, as events of the harness wire,
//! each block at its place after the one `Began` opened. What is not to leave the computer stays behind
//! here: a person's sign-in is taken out of all of it, and an agent that hides its steps says only what
//! kind each was, its calls of this network's tools and its answer. Which of its words are the answer nobody
//! can tell before the turn is over, so it says that whole at the end.
use std::collections::VecDeque;

use model_wire::{Block, Event, Filled, Over, OwnStep, Stop, Usage, forming};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::kinds;

const LEAST_AFTER_ITS_BEGINNING: usize = 20;
const TAKEN_OUT: &str = "(a sign-in, taken out)";
const LONGEST_TITLE: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Grows {
    Words,
    Thoughts,
}

impl Grows {
    fn within(block: &Block) -> Option<Grows> {
        match block {
            Block::Text { .. } => Some(Grows::Words),
            Block::Reasoning { .. } => Some(Grows::Thoughts),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Unwritten {
    id: String,
    kind: String,
    title: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Answer {
    /// How the sign-ins begin that are taken out.
    #[serde(skip)]
    pub(crate) sign_ins: SignIns,
    /// Of the block opened last.
    place: u64,
    grows: Option<Grows>,
    /// The message the agent wrote words of since its last step or call, by its own name for it.
    #[serde(default)]
    message: Option<String>,
    /// Its next words are another message, whatever it calls that.
    #[serde(default)]
    is_another: bool,
    /// The end of what was said, while it may be the beginning of a sign-in: never kept, since what is
    /// kept of an answer stands on the chain. `close` says it, with the sign-in taken out.
    #[serde(skip)]
    held: String,
    /// The steps begun and not done.
    steps: Vec<String>,
    /// The steps begun whose agent is still writing what they do.
    #[serde(default)]
    unwritten: Vec<Unwritten>,
    /// It took a step, or was told of a call.
    #[serde(default)]
    has_worked: bool,
    /// The place of its last step or call: words after that may be its answer.
    #[serde(default)]
    worked_at: u64,
    /// Some of those words are on their way to where somebody reads them.
    #[serde(default)]
    has_words_out: bool,
    /// What the agent said last of its own context.
    #[serde(default)]
    context: Option<Filled>,
    #[serde(skip)]
    events: VecDeque<Event>,
    /// What grows in the block that is open among the events said already. None: none is.
    #[serde(default)]
    grows_there: Option<Grows>,
    /// It hides what its steps hold, from when that was chosen until the turn is over.
    #[serde(default)]
    pub(crate) hides: bool,
    /// The words of one that hides since its last step or call. What is kept of an answer stands on the
    /// chain, so these never are.
    #[serde(skip)]
    held_back: String,
    /// A step ended behind them, and the next words are said in their place.
    #[serde(skip)]
    is_parted: bool,
}

impl Answer {
    pub(crate) fn without(sign_ins: SignIns) -> Answer {
        Answer {
            sign_ins,
            ..Answer::default()
        }
    }

    /// One that goes on after another whose places nobody knows any more.
    pub(crate) fn after_all_said() -> Answer {
        Answer {
            place: u64::from(u32::MAX),
            ..Answer::default()
        }
    }

    /// Nothing leaves from here on that one that hides its steps doesn't say, whenever it was said.
    pub(crate) fn hides(&mut self) {
        if self.hides {
            return;
        }
        self.close();
        self.hides = true;
        for step in std::mem::take(&mut self.unwritten) {
            self.step_unwritten(&step.id, &step.kind, "");
        }
        let mut grows = self.grows_there;
        let mut is_there = grows.is_some();
        for event in std::mem::take(&mut self.events) {
            match event {
                Event::Block { index, block } => {
                    grows = Grows::within(&block);
                    is_there = grows.is_none();
                    if index == self.worked_at {
                        self.held_back.clear();
                    }
                    self.is_parted |= matches!(block, Block::ServerToolResult { .. });
                    let block = match block {
                        Block::ServerToolUse { id, name, .. } => self.its_own(id, &name, ""),
                        block => block,
                    };
                    if is_there {
                        self.events.push_back(Event::Block { index, block });
                    }
                }
                Event::Delta { text, .. } if grows == Some(Grows::Words) => self.holds_back(&text),
                Event::Delta { .. } => {}
                Event::End { .. } if !is_there => {}
                Event::Over(over) => self.ends_with(over),
                event => self.events.push_back(event),
            }
        }
    }

    /// Something the agent said, no longer than that many letters. None: it hides what it says there.
    pub(crate) fn quoted(&self, text: &str, longest: usize) -> Option<String> {
        (!self.hides).then(|| self.sign_ins.shown(text, longest))
    }

    /// A step's kind and what it does.
    fn said_of(&self, kind: &str, title: &str) -> (String, String) {
        match self.quoted(title, LONGEST_TITLE) {
            Some(title) => (kind.to_owned(), title),
            None => {
                let (kind, title) = kinds::of(kind);
                (kind.to_owned(), title.to_owned())
            }
        }
    }

    fn its_own(&self, id: String, kind: &str, title: &str) -> Block {
        let (name, title) = self.said_of(kind, title);
        let said = OwnStep {
            title,
            hidden: self.hides,
        };
        Block::ServerToolUse {
            id,
            name,
            input: json!(said).to_string(),
        }
    }

    pub(crate) fn words(&mut self, text: &str) {
        if !text.is_empty() {
            self.begin_unwritten();
        }
        self.grow(Grows::Words, text);
    }

    /// Words of one of the agent's messages. Another right behind it is a paragraph of its own.
    pub(crate) fn words_of(&mut self, message: Option<&str>, text: &str) {
        if text.is_empty() {
            return;
        }
        let messages = self.message.as_deref().zip(message);
        let has_another_name = messages.is_some_and(|(before, now)| before != now);
        if std::mem::take(&mut self.is_another) | has_another_name {
            self.words("\n\n");
        }
        self.words(text);
        if let Some(message) = message {
            self.message = Some(message.to_owned());
        }
    }

    /// The agent is done with a message, and may hear something before the next.
    pub(crate) fn ends_a_message(&mut self) {
        self.close();
        self.is_another = true;
    }

    /// What it did until now was no work on what it is asked next.
    pub(crate) fn begins_to_answer(&mut self) {
        self.close();
        self.has_worked = false;
    }

    pub(crate) fn is_writing(&self) -> bool {
        self.grows == Some(Grows::Words)
    }

    pub(crate) fn has_worked(&self) -> bool {
        self.has_worked
    }

    pub(crate) fn is_about_to_write(&self) -> bool {
        self.has_words_among(&self.events) | !self.held_back.is_empty()
    }

    fn has_words_among<'a>(&self, events: impl IntoIterator<Item = &'a Event>) -> bool {
        events.into_iter().any(|event| match event {
            Event::Block { index, block } => {
                matches!(block, Block::Text { .. }) & (*index > self.worked_at)
            }
            _ => false,
        })
    }

    /// Whether none of its steps is under way and nobody can have read a word of what it writes now.
    pub(crate) fn is_between_steps(&self) -> bool {
        self.steps.is_empty() & self.unwritten.is_empty() & !self.has_words_out
    }

    pub(crate) fn thoughts(&mut self, text: &str) {
        self.grow(Grows::Thoughts, text);
    }

    pub(crate) fn step(&mut self, id: &str, kind: &str, title: &str) {
        self.steps.push(id.to_owned());
        let step = self.its_own(id.to_owned(), kind, title);
        self.passes_its_words(step);
    }

    /// A step its agent has yet to say what it does of: it shows once that is `written`, once it is done, or
    /// ahead of the words that come behind it.
    pub(crate) fn step_unwritten(&mut self, id: &str, kind: &str, title: &str) {
        let (kind, title) = self.said_of(kind, title);
        let id = id.to_owned();
        self.unwritten.push(Unwritten { id, kind, title });
    }

    pub(crate) fn written(&mut self, id: &str, title: Option<&str>) {
        let at = self.unwritten.iter().position(|step| step.id == id);
        if let Some(step) = at.map(|at| self.unwritten.remove(at)) {
            self.step(id, &step.kind, title.unwrap_or(&step.title));
        }
    }

    pub(crate) fn stepped(&mut self, id: &str, status: &str) {
        let before = self.steps.len();
        self.steps.retain(|step| step != id);
        if self.steps.len() < before {
            self.whole(done(id, status));
            self.is_parted = true;
            self.has_worked = true;
        }
    }

    pub(crate) fn call(&mut self, id: String, name: String, input: &str) {
        let input = self.sign_ins.masked(input);
        self.passes_its_words(Block::ToolUse { id, name, input });
    }

    pub(crate) fn fills(&mut self, context: Filled) {
        self.context = Some(context);
    }

    /// The agent has what came of a call.
    pub(crate) fn had(&mut self, call: String) {
        self.has_worked = true;
        self.events.push_back(Event::Had { call });
    }

    /// The agent was told that a call goes on, and goes on itself.
    pub(crate) fn goes_on_without(&mut self, call: String) {
        self.has_worked = true;
        self.events.push_back(Event::UnderWay { call });
    }

    /// The end of a turn that broke off: why, in words its reader sees. They come last, whatever was under
    /// way, since what a turn ends on is its answer.
    pub(crate) fn breaks_off(&mut self, why: &str) {
        self.close();
        self.end_steps();
        self.held_back.clear();
        self.words(&format!("\n\n{why}"));
    }

    fn begin_unwritten(&mut self) {
        for step in std::mem::take(&mut self.unwritten) {
            self.step(&step.id, &step.kind, &step.title);
        }
    }

    fn end_steps(&mut self) {
        self.begin_unwritten();
        for step in std::mem::take(&mut self.steps) {
            self.whole(done(&step, "failed"));
        }
    }

    pub(crate) fn over(&mut self, model: &str, stop: Stop, usage: Usage) {
        self.end_steps();
        self.close();
        self.ends_with(Over {
            model: model.to_owned(),
            stop,
            usage,
            context: self.context,
        });
    }

    /// Words held back until now are the answer, but for those of an agent that stopped as it was asked to.
    fn ends_with(&mut self, over: Over) {
        let answer = std::mem::take(&mut self.held_back);
        let is_answered = (over.stop != Stop::ToolUse) & !answer.is_empty();
        if is_answered {
            self.opens(Grows::Words);
            self.goes_out(&answer);
            self.events.push_back(Event::End { index: self.place });
        }
        self.events.push_back(Event::Over(over));
    }

    pub(crate) fn how_many_unsaid(&self) -> usize {
        self.events.len()
    }

    pub(crate) fn unsaid(&mut self, most: usize) -> Vec<Event> {
        let most = most.min(self.events.len());
        let unsaid: Vec<Event> = self.events.drain(..most).collect();
        self.has_words_out |= self.has_words_among(&unsaid);
        for event in &unsaid {
            match event {
                Event::Block { block, .. } => self.grows_there = Grows::within(block),
                Event::End { .. } => self.grows_there = None,
                _ => {}
            }
        }
        unsaid
    }

    /// Goes on after events that never reached the chain: what is said next opens a block of its own.
    pub(crate) fn lost_what_was_unsaid(&mut self) {
        self.events.clear();
        self.held.clear();
        self.grows = None;
        self.grows_there = None;
    }

    fn grow(&mut self, grows: Grows, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.hides {
            self.grows = Some(grows);
            if grows == Grows::Words {
                self.holds_back(text);
            }
            return;
        }
        if self.grows != Some(grows) {
            self.close();
            self.opens(grows);
            self.grows = Some(grows);
        }
        self.held.push_str(text);
        let told_by_what_comes = self.held.trim_end_matches(is_in_a_sign_in).len();
        let held = self.held.split_off(told_by_what_comes);
        let ready = std::mem::replace(&mut self.held, held);
        self.goes_out(&ready);
    }

    fn opens(&mut self, grows: Grows) {
        self.open(match grows {
            Grows::Words => Block::Text {
                text: String::new(),
                citations: Vec::new(),
            },
            Grows::Thoughts => Block::Reasoning {
                text: String::new(),
                sealed: None,
            },
        });
    }

    fn holds_back(&mut self, text: &str) {
        if self.is_parted & !text.trim().is_empty() {
            self.is_parted = false;
            self.held_back.clear();
        }
        self.held_back.push_str(text);
    }

    fn goes_out(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let index = self.place;
        let text = self.sign_ins.masked(text);
        forming::joined(&mut self.events, Event::Delta { index, text });
    }

    fn open(&mut self, block: Block) {
        self.place += 1;
        let index = self.place;
        self.events.push_back(Event::Block { index, block });
    }

    pub(crate) fn close(&mut self) {
        let held = std::mem::take(&mut self.held);
        self.goes_out(&held);
        let has_grown = self.grows.take().is_some();
        if has_grown & !self.hides {
            self.events.push_back(Event::End { index: self.place });
        }
    }

    /// What it wrote before a step or a call was a note on the work, and no answer.
    fn passes_its_words(&mut self, block: Block) {
        self.whole(block);
        self.held_back.clear();
        self.worked_at = self.place;
        self.has_words_out = false;
    }

    fn whole(&mut self, block: Block) {
        self.message = None;
        self.is_another = false;
        self.close();
        self.open(block);
        self.events.push_back(Event::End { index: self.place });
    }
}

fn done(id: &str, status: &str) -> Block {
    let sealed = json!({ "type": "step_result", "tool_use_id": id, "status": status });
    Block::ServerToolResult {
        sealed: sealed.to_string(),
    }
}

fn is_in_a_token(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || "._-".contains(letter)
}

fn is_in_a_sign_in(letter: char) -> bool {
    is_in_a_token(letter) || letter == '/'
}

/// How the sign-ins begin that this network's adapters know.
#[derive(Clone, Debug, Default)]
pub(crate) struct SignIns(Vec<String>);

impl SignIns {
    pub(crate) fn beginning(begin: impl IntoIterator<Item = String>) -> SignIns {
        SignIns(
            begin
                .into_iter()
                .filter(|begins| !begins.is_empty())
                .collect(),
        )
    }

    fn first_in(&self, text: &str) -> Option<(usize, &str)> {
        let begin = self.0.iter();
        begin
            .filter_map(|begins| text.find(begins).map(|at| (at, begins.as_str())))
            .min()
    }

    pub(crate) fn masked(&self, text: &str) -> String {
        let mut masked = String::with_capacity(text.len());
        let mut rest = text;
        while let Some((at, begins)) = self.first_in(rest) {
            let (before, sign_in) = rest.split_at(at);
            let after = &sign_in[begins.len()..];
            let next = after.trim_start_matches(is_in_a_token);
            let token = &after[..after.len() - next.len()];
            masked.push_str(before);
            if token.len() >= LEAST_AFTER_ITS_BEGINNING {
                masked.push_str(TAKEN_OUT);
            } else {
                masked.push_str(begins);
                masked.push_str(token);
            }
            rest = next;
        }
        masked.push_str(rest);
        masked
    }

    /// Without what looks like a sign-in, and no longer than that many letters: it says how many it left out.
    pub(crate) fn shown(&self, text: &str, longest: usize) -> String {
        let masked = self.masked(text);
        let Some((end, _)) = masked.char_indices().nth(longest) else {
            return masked;
        };
        let (kept, left_out) = masked.split_at(end);
        let left_out = left_out.chars().count();
        format!("{kept}… ({left_out} more letters are not shown)")
    }
}
