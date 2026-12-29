//! llama.cpp's server as the harness wire: a request as the body of its chat completions, the streamed chunks
//! folded into harness events, a refusal read as a failure, and what it says of the models it serves.
use std::collections::BTreeMap;

use serde_json::{Value, json};

use model_adapter_trait::events;
use model_adapter_trait::summary::Metered;
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Model, Offered, PDF, Reply, Request, Shown, Stop,
    Thinking, Usage, UserBlock, page_words,
};

pub const PROVIDER: &str = "llamacpp";
pub const COMPLETIONS: &str = "/v1/chat/completions";
pub const LISTED: &str = "/v1/models";
const DONE: &str = "[DONE]";
const MADE_ID: &str = "chat-call-";
const UNREAD_PDF: &str = "[a PDF, which this model can't read]";
const FAILED: &str = "Error: ";

fn rows(body: &[u8]) -> Option<Vec<Value>> {
    let mut value: Value = serde_json::from_slice(body).ok()?;
    match value.get_mut("data")?.take() {
        Value::Array(rows) => Some(rows),
        _ => None,
    }
}

fn id_of(row: &Value) -> Option<&str> {
    row["id"].as_str()
}

/// The models a server says it serves, by the names it gives them: a file's, or an alias.
pub fn offered(body: &[u8]) -> Option<Vec<Offered>> {
    let rows = rows(body)?;
    let offered = rows.iter().filter_map(id_of).map(|id| Offered {
        id: id.to_owned(),
        name: id.to_owned(),
        priority: None,
        draws: false,
    });
    Some(offered.collect())
}

/// What a server says of one of its models. It answers a call for a model it doesn't serve with the one
/// it does, so that is told here.
pub fn model(body: &[u8], name: &str) -> Result<Model, Failure> {
    let unread = || Failure::new(Class::Wire, "llama.cpp named no list of models that reads");
    let rows = rows(body).ok_or_else(unread)?;
    let Some(row) = rows.iter().find(|row| id_of(row) == Some(name)) else {
        let served: Vec<&str> = rows.iter().filter_map(id_of).collect();
        let why = format!(
            "this llama.cpp server has no model {name}: it has {}",
            served.join(", ")
        );
        return Err(Failure::new(Class::Provider, why));
    };
    let window = row["meta"]["n_ctx"].as_u64();
    Ok(Model {
        provider: PROVIDER.to_owned(),
        window: window.filter(|tokens| *tokens > 0),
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
                        Shown::SealedImage { .. } | Shown::Kept { .. } => {}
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
            UserBlock::Text { .. }
            | UserBlock::SealedImage { .. }
            | UserBlock::Kept { .. }
            | UserBlock::Tools { .. } => {}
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

fn assistant_message(blocks: &[Block]) -> Option<Value> {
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
        message["reasoning_content"] = json!(reasoning.join("\n\n"));
    }
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    Some(message)
}

pub fn body(request: &Request) -> Value {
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
                if let Some(said) = assistant_message(blocks) {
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
enum Streaming {
    Thought,
    Text,
}

/// A server says why it stopped, then what it used, then that it is done: the reply is made at the last.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fold {
    asked: String,
    model: String,
    response: String,
    open: Option<(u64, Streaming)>,
    said: BTreeMap<u64, Block>,
    calls: BTreeMap<u64, u64>,
    finish: Option<String>,
    usage: Option<Value>,
    used: Option<Usage>,
    events: u64,
}

impl events::Fold for Fold {
    type Said = Event;

    fn begun(asked: &str) -> Fold {
        Fold {
            asked: asked.to_owned(),
            model: String::new(),
            response: String::new(),
            open: None,
            said: BTreeMap::new(),
            calls: BTreeMap::new(),
            finish: None,
            usage: None,
            used: None,
            events: 0,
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

impl Metered for Fold {
    fn used(&self) -> Option<Usage> {
        self.used
    }
}

impl Fold {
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
        if let Some(failure) = streamed_failure(&chunk) {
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
            events.extend(self.close());
            let calls = std::mem::take(&mut self.calls).into_values();
            events.extend(calls.map(|index| Event::End { index }));
            self.finish = Some(reason.to_owned());
        }
        events
    }

    fn grown(&mut self, delta: &Value) -> Vec<Event> {
        let mut events = Vec::new();
        let thought = (delta["reasoning_content"].as_str()).filter(|text| !text.is_empty());
        if let Some(text) = thought {
            events.extend(self.stream(Streaming::Thought, text));
        }
        let text = delta["content"].as_str().filter(|text| !text.is_empty());
        if let Some(text) = text {
            events.extend(self.stream(Streaming::Text, text));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            events.extend(self.call(call));
        }
        events
    }

    fn stream(&mut self, kind: Streaming, text: &str) -> Vec<Event> {
        let mut events = Vec::new();
        let index = match self.open {
            Some((index, open)) if open == kind => index,
            _ => {
                events.extend(self.close());
                let block = match kind {
                    Streaming::Thought => Block::Reasoning {
                        text: String::new(),
                        sealed: None,
                    },
                    Streaming::Text => Block::Text {
                        text: String::new(),
                        citations: Vec::new(),
                    },
                };
                let index = self.opened(block.clone());
                self.open = Some((index, kind));
                events.push(Event::Block { index, block });
                index
            }
        };
        events.push(self.grow(index, text));
        events
    }

    fn call(&mut self, call: &Value) -> Vec<Event> {
        let place = call["index"].as_u64().unwrap_or(self.calls.len() as u64);
        let function = &call["function"];
        let mut events: Vec<Event> = self.close().into_iter().collect();
        let index = match self.calls.get(&place) {
            Some(index) => *index,
            None => {
                let given = call["id"].as_str().filter(|id| !id.is_empty());
                let made = || format!("{MADE_ID}{}-{place}", self.response);
                let block = Block::ToolUse {
                    id: given.map_or_else(made, str::to_owned),
                    name: function["name"].as_str().unwrap_or_default().to_owned(),
                    input: String::new(),
                };
                let index = self.opened(block.clone());
                self.calls.insert(place, index);
                events.push(Event::Block { index, block });
                index
            }
        };
        let arguments = match &function["arguments"] {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            whole => whole.to_string(),
        };
        if !arguments.is_empty() {
            events.push(self.grow(index, &arguments));
        }
        events
    }

    fn opened(&mut self, block: Block) -> u64 {
        let index = self.said.len() as u64;
        self.said.insert(index, block);
        index
    }

    fn grow(&mut self, index: u64, text: &str) -> Event {
        if let Some(
            Block::Text { text: held, .. }
            | Block::Reasoning { text: held, .. }
            | Block::ToolUse { input: held, .. },
        ) = self.said.get_mut(&index)
        {
            held.push_str(text);
        }
        Event::Delta {
            index,
            text: text.to_owned(),
        }
    }

    fn close(&mut self) -> Option<Event> {
        let (index, _) = self.open.take()?;
        Some(Event::End { index })
    }

    fn reply(&mut self, reason: &str) -> Event {
        let calls = (self.said.values()).any(|block| matches!(block, Block::ToolUse { .. }));
        let (stop, stop_details) = match (reason, calls) {
            ("length", _) => (Stop::MaxTokens, None),
            ("content_filter", _) => (Stop::Refusal, Some(reason.to_owned())),
            (_, true) => (Stop::ToolUse, None),
            ("stop", false) => (Stop::EndTurn, None),
            (_, false) => {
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
            lane: Lane::of(PROVIDER, &self.asked),
            said: std::mem::take(&mut self.said).into_values().collect(),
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

struct Wrong {
    kind: Option<String>,
    said: Option<String>,
}

impl Wrong {
    fn of(value: &Value) -> Option<Wrong> {
        let error = value.get("error").filter(|error| !error.is_null())?;
        let word = |key: &str| error[key].as_str().map(str::to_owned);
        Some(Wrong {
            kind: word("type"),
            said: word("message"),
        })
    }

    fn class(&self) -> Option<Class> {
        let kind = self.kind.as_deref().unwrap_or_default();
        let said = self.said.as_deref().unwrap_or_default().to_lowercase();
        let overflows = kind == "exceed_context_size_error" || said.contains("context size");
        let blames_a_picture = ["image input", "multimodal"]
            .iter()
            .any(|words| said.contains(words));
        match (overflows, blames_a_picture) {
            (true, _) => Some(Class::Overflow),
            (false, true) => Some(Class::Pictures),
            (false, false) => None,
        }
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

fn streamed_failure(chunk: &Value) -> Option<Failure> {
    let wrong = Wrong::of(chunk)?;
    let message = format!("the model's reply failed as it streamed, {}", wrong.words());
    Some(Failure::new(
        wrong.class().unwrap_or(Class::Provider),
        message,
    ))
}

pub fn refuses_account(status: u16) -> bool {
    status == 401
}

pub fn refused(status: u16, body: &[u8]) -> Failure {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let wrong = Wrong::of(&value);
    let message = match (&wrong, page_words(body)) {
        (Some(wrong), _) => format!("the model's server answered {status}, {}", wrong.words()),
        (None, Some(page)) => format!("the model's server answered {status}: {page}"),
        (None, None) => format!("the model's server answered {status}"),
    };
    let class = match (wrong.and_then(|wrong| wrong.class()), status) {
        (Some(class), _) => class,
        (None, 429 | 500..) => Class::Overloaded,
        (None, _) => Class::Provider,
    };
    Failure::new(class, message)
}
