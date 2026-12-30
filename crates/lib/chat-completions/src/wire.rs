//! OpenAI's chat completions as the harness wire: a request as the body of one, the streamed chunks folded
//! into harness events, a refusal read as a failure, and what a server says of the models it serves.
use std::marker::PhantomData;

use serde_json::{Value, json};

use model_adapter_trait::events;
use model_adapter_trait::summary::Metered;
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Model, Offered, PDF, Reply, Request, Shown, Stop,
    Thinking, Usage, UserBlock, page_words,
};

use crate::Server;

pub const COMPLETIONS: &str = "/v1/chat/completions";
pub const LISTED: &str = "/v1/models";
const DONE: &str = "[DONE]";
const MADE_ID: &str = "chat-call-";
const UNREAD_PDF: &str = "[a PDF, which this model can't read]";
const FAILED: &str = "Error: ";

fn rows<S: Server>(body: &[u8]) -> Result<Vec<Value>, Failure> {
    let mut value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    match value.get_mut("data").map(Value::take) {
        Some(Value::Array(rows)) => Ok(rows),
        _ => {
            let why = format!("{} named no list of models that reads", S::NAME);
            Err(Failure::new(Class::Wire, why))
        }
    }
}

fn id_of(row: &Value) -> Option<&str> {
    row["id"].as_str()
}

/// The models a server says it serves, by the names it gives them: a file's, or an alias.
pub fn offered<S: Server>(body: &[u8]) -> Result<Vec<Offered>, Failure> {
    let rows = rows::<S>(body)?;
    let offered = rows.iter().filter_map(id_of).map(|id| Offered {
        id: id.to_owned(),
        name: id.to_owned(),
        priority: None,
        draws: false,
    });
    Ok(offered.collect())
}

/// What a server says of one of its models. One that lacks it is told here, since some servers answer a
/// call for a model they don't serve with the one they do.
pub fn model<S: Server>(body: &[u8], name: &str) -> Result<Model, Failure> {
    let rows = rows::<S>(body)?;
    let Some(row) = rows.iter().find(|row| id_of(row) == Some(name)) else {
        let served: Vec<&str> = rows.iter().filter_map(id_of).collect();
        let why = format!(
            "this {} server has no model {name}: it has {}",
            S::NAME,
            served.join(", ")
        );
        return Err(Failure::new(Class::Provider, why));
    };
    Ok(Model {
        provider: S::PROVIDER.to_owned(),
        window: S::window(row, &rows).filter(|tokens| *tokens > 0),
        pictures: None,
    })
}

/// How hard a model is told to think. One kept from thinking calls few of its tools right (4 of 24, and
/// 24 of 24 where it thought), so with tools it is never told not to.
fn effort(request: &Request, thinking: Thinking) -> Option<&'static str> {
    match thinking {
        Thinking::Off => request.tools.is_empty().then_some("none"),
        Thinking::Low => Some("low"),
        Thinking::Medium => Some("medium"),
        Thinking::High => Some("high"),
        Thinking::Xhigh => Some("xhigh"),
        Thinking::Max => Some("max"),
    }
}

enum Said {
    Text(String),
    Picture(Value),
}

/// A model that sees none refuses a picture as one, and is asked again with words in its place.
fn picture(media: &str, data: &str) -> Said {
    match media {
        PDF => Said::Text(UNREAD_PDF.to_owned()),
        _ => Said::Picture(json!({
            "type": "image_url",
            "image_url": { "url": format!("data:{media};base64,{data}") },
        })),
    }
}

fn content(said: Vec<Said>) -> Value {
    let shows = said.iter().any(|said| matches!(said, Said::Picture(_)));
    if shows {
        let parts = said.into_iter().map(|said| match said {
            Said::Text(text) => json!({ "type": "text", "text": text }),
            Said::Picture(part) => part,
        });
        return Value::Array(parts.collect());
    }
    let texts = said.into_iter().filter_map(|said| match said {
        Said::Text(text) => Some(text),
        Said::Picture(_) => None,
    });
    Value::String(texts.collect::<Vec<_>>().join("\n\n"))
}

fn user_message(said: Vec<Said>) -> Option<Value> {
    (!said.is_empty()).then(|| json!({ "role": "user", "content": content(said) }))
}

fn user_messages(mut said: Vec<Said>, blocks: &[UserBlock]) -> Vec<Value> {
    let mut messages = Vec::new();
    for block in blocks {
        match block {
            UserBlock::Text { text } if !text.is_empty() => said.push(Said::Text(text.clone())),
            UserBlock::Image { media, data } => said.push(picture(media, data)),
            UserBlock::Result {
                call,
                failed,
                content,
            } => {
                let mut words = Vec::new();
                for shown in content {
                    match shown {
                        Shown::Text { text } => words.push(text.clone()),
                        Shown::Image { media, data } => match picture(media, data) {
                            Said::Text(text) => words.push(text),
                            shown => said.push(shown),
                        },
                        Shown::Kept { .. } => {}
                    }
                }
                let begins = match failed {
                    true => FAILED,
                    false => "",
                };
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": call,
                    "content": format!("{begins}{}", words.join("\n")),
                }));
            }
            UserBlock::Text { .. } | UserBlock::Kept { .. } | UserBlock::Tools { .. } => {}
        }
    }
    messages.extend(user_message(said));
    messages
}

/// A summary goes as words told to the model, not as its own: many a model's chat template refuses a
/// conversation in which nobody asks anything, as what comes after a summary can be results alone.
fn summaries(blocks: &[Block]) -> impl Iterator<Item = Said> {
    blocks.iter().filter_map(|block| match block {
        Block::Summary { text, .. } if !text.is_empty() => Some(Said::Text(text.clone())),
        _ => None,
    })
}

fn assistant_message<S: Server>(blocks: &[Block]) -> Option<Value> {
    let mut said = Vec::new();
    let mut reasoning = Vec::new();
    let mut calls = Vec::new();
    for block in blocks {
        match block {
            Block::Text { text, .. } if !text.is_empty() => said.push(text.as_str()),
            Block::Reasoning { text, .. } if !text.is_empty() => reasoning.push(text.as_str()),
            Block::ToolUse { id, name, input } => {
                let arguments = match input.trim().is_empty() {
                    true => "{}",
                    false => input.as_str(),
                };
                calls.push(json!({
                    "id": id,
                    "type": "function",
                    "function": { "name": name, "arguments": arguments },
                }));
            }
            _ => {}
        }
    }
    if said.is_empty() && calls.is_empty() {
        return None;
    }
    let mut message = json!({ "role": "assistant", "content": said.join("\n\n") });
    if !reasoning.is_empty() {
        message[S::REASONING] = json!(reasoning.join("\n\n"));
    }
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    Some(message)
}

pub fn body<S: Server>(request: &Request) -> Value {
    let system: Vec<&str> = (request.system.iter())
        .map(String::as_str)
        .filter(|text| !text.is_empty())
        .collect();
    let mut messages = Vec::new();
    if !system.is_empty() {
        messages.push(json!({ "role": "system", "content": system.join("\n\n") }));
    }
    let mut told = Vec::new();
    for message in &request.messages {
        match message {
            Message::User { blocks } => {
                messages.extend(user_messages(std::mem::take(&mut told), blocks));
            }
            Message::Assistant { blocks, .. } => {
                told.extend(summaries(blocks));
                if let Some(said) = assistant_message::<S>(blocks) {
                    messages.extend(user_message(std::mem::take(&mut told)));
                    messages.push(said);
                }
            }
        }
    }
    messages.extend(user_message(told));
    let mut body = json!({
        "model": request.model,
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if request.max_tokens > 0 {
        body["max_tokens"] = json!(request.max_tokens);
    }
    if let Some(effort) = request
        .thinking
        .and_then(|thinking| effort(request, thinking))
    {
        body["reasoning_effort"] = json!(effort);
    }
    if !request.tools.is_empty() {
        let tools = request.tools.iter().map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.schema,
                },
            })
        });
        body["tools"] = Value::Array(tools.collect());
    }
    body
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Forming {
    Thought,
    Text,
    Call { place: u64 },
}

/// A server says why it stopped, then what it used, then that it is done: the reply is made at the last.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound = "")]
pub struct Fold<S> {
    asked: String,
    model: String,
    response: String,
    /// The last of them is the one forming, while one is.
    said: Vec<Block>,
    forming: Option<Forming>,
    calls: u64,
    finish: Option<String>,
    usage: Option<Value>,
    used: Option<Usage>,
    events: u64,
    #[serde(skip)]
    server: PhantomData<S>,
}

impl<S: Server> events::Fold for Fold<S> {
    type Said = Event;

    fn begun(asked: &str) -> Fold<S> {
        Fold {
            asked: asked.to_owned(),
            model: String::new(),
            response: String::new(),
            said: Vec::new(),
            forming: None,
            calls: 0,
            finish: None,
            usage: None,
            used: None,
            events: 0,
            server: PhantomData,
        }
    }

    fn event(&mut self, data: &str) -> Vec<Event> {
        self.events += 1;
        match data.trim() {
            DONE => vec![self.last()],
            data => self.read(data),
        }
    }

    fn cut(&mut self) -> Event {
        self.last()
    }
}

impl<S: Server> Metered for Fold<S> {
    fn used(&self) -> Option<Usage> {
        self.used
    }
}

impl<S: Server> Fold<S> {
    fn last(&mut self) -> Event {
        match self.finish.take() {
            Some(reason) => self.reply(&reason),
            None => {
                let message = format!(
                    "the model's reply ended after {} events, before the model finished it",
                    self.events
                );
                Event::Failed(Failure::new(Class::Dropped, message))
            }
        }
    }

    fn read(&mut self, data: &str) -> Vec<Event> {
        let Ok(chunk) = serde_json::from_str::<Value>(data) else {
            let message = format!("event {} is not JSON", self.events);
            return vec![Event::Failed(Failure::new(Class::Wire, message))];
        };
        if let Some(failure) = streamed_failure::<S>(&chunk) {
            return vec![Event::Failed(failure)];
        }
        if let Some(model) = chunk["model"].as_str().filter(|model| !model.is_empty()) {
            self.model = model.to_owned();
        }
        if let Some(id) = chunk["id"].as_str() {
            self.response = id.to_owned();
        }
        if chunk["usage"].is_object() {
            self.usage = Some(chunk["usage"].clone());
        }
        let choice = &chunk["choices"][0];
        let mut events = self.grown(&choice["delta"]);
        if let Some(reason) = choice["finish_reason"].as_str() {
            events.extend(self.stopped(reason));
            self.finish = Some(reason.to_owned());
        }
        events
    }

    /// Nothing is said between two pieces of one call, so more of the call that is forming comes before
    /// whatever else its chunk says.
    fn grown(&mut self, delta: &Value) -> Vec<Event> {
        let calls = delta["tool_calls"].as_array().into_iter().flatten();
        let (more, new): (Vec<&Value>, Vec<&Value>) = calls.partition(|call| {
            let place = self.place(call);
            self.forming == Some(Forming::Call { place })
        });
        let mut events = Vec::new();
        for call in more {
            events.extend(self.call(call));
        }
        let thought = (delta[S::REASONING].as_str()).filter(|text| !text.is_empty());
        if let Some(text) = thought {
            let block = Block::Reasoning {
                text: String::new(),
                sealed: None,
            };
            events.extend(self.says(Forming::Thought, block, text));
        }
        let text = delta["content"].as_str().filter(|text| !text.is_empty());
        if let Some(text) = text {
            let block = Block::Text {
                text: String::new(),
                citations: Vec::new(),
            };
            events.extend(self.says(Forming::Text, block, text));
        }
        for call in new {
            events.extend(self.call(call));
        }
        events
    }

    fn place(&self, call: &Value) -> u64 {
        call["index"].as_u64().unwrap_or(self.calls)
    }

    fn call(&mut self, call: &Value) -> Vec<Event> {
        let place = self.place(call);
        let forming = Forming::Call { place };
        if self.forming != Some(forming) && place < self.calls {
            let message = format!("the model's reply went on with call {place}, which had ended");
            return vec![Event::Failed(Failure::new(Class::Wire, message))];
        }
        self.calls = place.saturating_add(1);
        let function = &call["function"];
        let given = call["id"].as_str().filter(|id| !id.is_empty());
        let made = || format!("{MADE_ID}{}-{place}", self.response);
        let block = Block::ToolUse {
            id: given.map_or_else(made, str::to_owned),
            name: function["name"].as_str().unwrap_or_default().to_owned(),
            input: String::new(),
        };
        let arguments = match &function["arguments"] {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            whole => whole.to_string(),
        };
        self.says(forming, block, &arguments)
    }

    /// More of the block that is forming, or the first of a new one, which ends the one before it.
    fn says(&mut self, forming: Forming, block: Block, text: &str) -> Vec<Event> {
        let mut events = Vec::new();
        if self.forming != Some(forming) {
            events.extend(self.ended());
            self.forming = Some(forming);
            self.said.push(block.clone());
            let index = self.newest();
            events.push(Event::Block { index, block });
        }
        if !text.is_empty() {
            events.push(self.grow(text));
        }
        events
    }

    fn grow(&mut self, text: &str) -> Event {
        if let Some(
            Block::Text { text: held, .. }
            | Block::Reasoning { text: held, .. }
            | Block::ToolUse { input: held, .. },
        ) = self.said.last_mut()
        {
            held.push_str(text);
        }
        Event::Delta {
            index: self.newest(),
            text: text.to_owned(),
        }
    }

    fn newest(&self) -> u64 {
        self.said.len().saturating_sub(1) as u64
    }

    fn ended(&mut self) -> Option<Event> {
        self.forming.take()?;
        Some(Event::End {
            index: self.newest(),
        })
    }

    /// harness runs a call as it ends, so one that the model did not finish never ends and is no part of
    /// the answer.
    fn stopped(&mut self, reason: &str) -> Option<Event> {
        let finished = matches!(reason, "stop" | "tool_calls");
        if !finished && matches!(self.forming, Some(Forming::Call { .. })) {
            self.forming = None;
            self.said.pop();
        }
        self.ended()
    }

    fn reply(&mut self, reason: &str) -> Event {
        let calls = (self.said.iter()).any(|block| matches!(block, Block::ToolUse { .. }));
        let (stop, stop_details) = match (reason, calls) {
            ("length", _) => (Stop::MaxTokens, None),
            ("content_filter", _) => (Stop::Refusal, Some(reason.to_owned())),
            ("stop" | "tool_calls", true) => (Stop::ToolUse, None),
            ("stop", false) => (Stop::EndTurn, None),
            _ => {
                let message = format!("the model's reply ended with {reason}");
                return Event::Failed(Failure::new(Class::Provider, message));
            }
        };
        let read = self.usage.as_ref().and_then(usage_of);
        self.used = read.map(|(usage, _)| usage);
        let model = match self.model.is_empty() {
            true => self.asked.clone(),
            false => self.model.clone(),
        };
        Event::Reply(Reply {
            model,
            lane: Lane::of(S::PROVIDER, &self.asked),
            said: std::mem::take(&mut self.said),
            stop,
            usage: read.map_or_else(Usage::default, |(usage, _)| usage),
            prompt: read.map(|(_, prompt)| prompt),
            context: None,
            stop_details,
        })
    }
}

fn usage_of(usage: &Value) -> Option<(Usage, u64)> {
    let prompt = usage["prompt_tokens"].as_u64()?;
    let cached = usage["prompt_tokens_details"]["cached_tokens"]
        .as_u64()
        .unwrap_or_default();
    let usage = Usage {
        input: prompt.saturating_sub(cached),
        output: usage["completion_tokens"].as_u64().unwrap_or_default(),
        cache_read: cached,
        cache_write: 0,
    };
    Some((usage, prompt))
}

/// What a server says went wrong.
pub struct Wrong {
    pub kind: Option<String>,
    pub said: Option<String>,
}

impl Wrong {
    fn of(value: &Value) -> Option<Wrong> {
        let error = value.get("error").filter(|error| !error.is_null())?;
        let said = error.as_str().or_else(|| error["message"].as_str());
        Some(Wrong {
            kind: error["type"].as_str().map(str::to_owned),
            said: said.map(str::to_owned),
        })
    }

    /// Whether its words hold one of `words`, which are given in small letters.
    pub fn says(&self, words: &[&str]) -> bool {
        let said = self.said.as_deref().unwrap_or_default().to_lowercase();
        words.iter().any(|words| said.contains(words))
    }

    fn words(&self) -> String {
        match (&self.kind, &self.said) {
            (Some(kind), Some(said)) => format!("{kind}: {said}"),
            (None, Some(said)) => said.clone(),
            (Some(kind), None) => kind.clone(),
            (None, None) => "an error it says nothing of".to_owned(),
        }
    }
}

fn streamed_failure<S: Server>(chunk: &Value) -> Option<Failure> {
    let wrong = Wrong::of(chunk)?;
    let message = format!("the model's reply failed as it streamed, {}", wrong.words());
    let class = S::class(&wrong).unwrap_or(Class::Provider);
    Some(Failure::new(class, message))
}

pub fn refuses_account(status: u16) -> bool {
    status == 401
}

pub fn refused<S: Server>(status: u16, body: &[u8]) -> Failure {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let wrong = Wrong::of(&value);
    let message = match (&wrong, page_words(body)) {
        (Some(wrong), _) => format!("the model's server answered {status}, {}", wrong.words()),
        (None, Some(page)) => format!("the model's server answered {status}: {page}"),
        (None, None) => format!("the model's server answered {status}"),
    };
    let class = match (wrong.as_ref().and_then(S::class), status) {
        (Some(class), _) => class,
        (None, 429 | 500..) => Class::Overloaded,
        (None, _) => Class::Provider,
    };
    Failure::new(class, message)
}
