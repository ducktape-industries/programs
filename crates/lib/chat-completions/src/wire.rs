//! OpenAI's chat completions as the harness wire: a request as the body of one, the streamed chunks folded
//! into harness events, a refusal read as a failure, and what a server says of the models it serves.
use std::cmp::Reverse;

use serde_json::{Value, json};

use model_adapter_trait::summary::Metered;
use model_adapter_trait::{events, header};
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Model, Offered, PDF, Reply, Request, Shown, Stop,
    Thinking, Usage, UserBlock, page_words,
};

use crate::{Reasoning, Server};

const DONE: &str = "[DONE]";
const MADE_ID: &str = "chat-call-";
const UNREAD_PDF: &str = "[a PDF, which this model can't read]";
const FAILED: &str = "Error: ";
const RETRY_AFTER: &str = "retry-after";
const NAMED: usize = 20;
/// Where a delta holds what a model thought, by the servers there are.
const THOUGHT: [&str; 2] = ["reasoning_content", "reasoning"];
/// Where a row of a list says how many tokens a conversation may have.
const WINDOWS: [&str; 7] = [
    "/max_model_len",
    "/meta/n_ctx",
    "/context_length",
    "/context_window",
    "/max_context_length",
    "/limit/context",
    "/providers/0/context_length",
];
/// Where what an answer used says how much of it was read from memory.
const CACHED: [&str; 3] = [
    "/prompt_tokens_details/cached_tokens",
    "/prompt_cache_hit_tokens",
    "/cached_tokens",
];

/// The rows of a list as OpenAI has them, in `data`, or of one that is the list itself.
pub fn rows(listed: Value) -> Option<Vec<Value>> {
    let rows = match listed {
        Value::Object(mut listed) => listed.remove("data")?,
        listed => listed,
    };
    match rows {
        Value::Array(rows) => Some(rows),
        _ => None,
    }
}

/// What a model does that is no conversation, as its name says it.
const ELSEWISE: [&str; 14] = [
    "embed",
    "rerank",
    "guard",
    "safety",
    "moderation",
    "whisper",
    "transcribe",
    "speech",
    "voice",
    "tts",
    "image",
    "imagine",
    "video",
    "ocr",
];

/// Whether a row is of a model that converses, where the list says no more of it than its name. `others`
/// are what else the server's models are for.
pub fn converses(row: &Value, others: &[&str]) -> bool {
    let id = id_of(row).unwrap_or_default().to_ascii_lowercase();
    let mut elsewise = ELSEWISE.iter().chain(others);
    !elsewise.any(|does| id.contains(does))
}

fn listed(server: &Server, body: &[u8]) -> Result<Vec<Value>, Failure> {
    let listed = serde_json::from_slice(body).unwrap_or(Value::Null);
    (server.rows)(listed).ok_or_else(|| {
        let why = format!("{} named no list of models that reads", server.name);
        Failure::new(Class::Wire, why)
    })
}

fn id_of(row: &Value) -> Option<&str> {
    row["id"].as_str()
}

/// The numbers in a model's name that say which release it is, up to one that counts something else: a
/// date, or how many billion weights it has (`32b`).
fn release(id: &str) -> Vec<u64> {
    let ended = id.split_inclusive(|letter: char| !letter.is_ascii_digit());
    let numbers = ended.filter_map(|piece| {
        let digits = piece.trim_end_matches(|letter: char| !letter.is_ascii_digit());
        let number: u64 = digits.parse().ok()?;
        let counts = matches!(&piece[digits.len()..], "b" | "B" | "t" | "T" | "k" | "K");
        Some(number).filter(|_| !counts).or(Some(u64::MAX))
    });
    numbers.take_while(|number| *number < 100).collect()
}

/// The models a server says it serves, by the names it gives them: a file's, an alias or a maker's. Those
/// its adapter offers first come first, of each the newest release, and of one release the plainest name.
pub fn offered(server: &Server, body: &[u8]) -> Result<Vec<Offered>, Failure> {
    let rows = listed(server, body)?;
    let talk = rows.iter().filter(|row| (server.talks)(row));
    let mut offered: Vec<Offered> = talk
        .filter_map(|row| {
            let id = id_of(row)?;
            let name = row["name"]
                .as_str()
                .or_else(|| row["display_name"].as_str());
            Some(Offered {
                id: id.to_owned(),
                name: name
                    .filter(|name| !name.is_empty())
                    .unwrap_or(id)
                    .to_owned(),
                priority: None,
                draws: false,
            })
        })
        .collect();
    let mut first = Vec::new();
    for named in server.first {
        let (begins, holds) = named.split_once('*').unwrap_or((named, ""));
        let (mut line, others): (Vec<_>, Vec<_>) = offered.into_iter().partition(|model| {
            let rest = model.id.strip_prefix(begins);
            rest.is_some_and(|rest| rest.contains(holds))
        });
        line.sort_by_key(|model| (Reverse(release(&model.id)), model.id.len()));
        first.extend(line);
        offered = others;
    }
    first.extend(offered);
    Ok(first)
}

fn window(row: &Value, rows: &[Value]) -> Option<u64> {
    let said = |row: &Value| {
        let mut windows = WINDOWS.iter();
        windows.find_map(|at| row.pointer(at)?.as_u64().filter(|tokens| *tokens > 0))
    };
    let loaded_over = || rows.iter().find(|other| other["id"] == row["parent"]);
    said(row).or_else(|| said(loaded_over()?))
}

/// What a server says of one of its models. One that lacks it is told here, since some servers answer a
/// call for a model they don't serve with the one they do.
pub fn model(server: &Server, body: &[u8], name: &str) -> Result<Model, Failure> {
    let rows = listed(server, body)?;
    let row = rows.iter().find(|row| id_of(row) == Some(name));
    let is_lacking = row.is_none() && server.lists_all;
    if is_lacking {
        let served: Vec<&str> = rows.iter().filter_map(id_of).take(NAMED).collect();
        let why = format!(
            "this {} server has no model {name}: it has {}",
            server.name,
            served.join(", ")
        );
        return Err(Failure::new(Class::Provider, why));
    }
    Ok(Model {
        provider: server.provider.to_owned(),
        window: row.and_then(|row| window(row, &rows)),
        pictures: None,
    })
}

/// How hard a model is told to think. One kept from thinking calls few of its tools right (4 of 24, and
/// 24 of 24 where it thought), so with tools it is never told not to.
pub fn effort(request: &Request) -> Value {
    let effort = match request.thinking {
        None => return Value::Null,
        Some(Thinking::Off) if !request.tools.is_empty() => return Value::Null,
        Some(Thinking::Off) => "none",
        Some(Thinking::Low) => "low",
        Some(Thinking::Medium) => "medium",
        Some(Thinking::High) => "high",
        Some(Thinking::Xhigh) => "xhigh",
        Some(Thinking::Max) => "max",
    };
    json!({ "reasoning_effort": effort })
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

fn user_messages(server: &Server, mut said: Vec<Said>, blocks: &[UserBlock]) -> Vec<Value> {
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
                    "tool_call_id": (server.call_id)(call),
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

fn assistant_message(server: &Server, model: &str, blocks: &[Block]) -> Option<Value> {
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
                    "id": (server.call_id)(id),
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
    match (server.reasoning)(model) {
        Reasoning::Left => {}
        Reasoning::Sent(_) if reasoning.is_empty() => {}
        Reasoning::Sent(field) | Reasoning::Always(field) => {
            message[field] = json!(reasoning.join("\n\n"));
        }
    }
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    Some(message)
}

pub fn body(server: &Server, request: &Request) -> Value {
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
                let said = std::mem::take(&mut told);
                messages.extend(user_messages(server, said, blocks));
            }
            Message::Assistant { blocks, .. } => {
                told.extend(summaries(blocks));
                if let Some(said) = assistant_message(server, &request.model, blocks) {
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
    });
    if server.asks_for_usage {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if request.max_tokens > 0 {
        body[server.length] = json!(request.max_tokens);
    }
    if let Value::Object(beside) = (server.says)(request) {
        for (field, says) in beside {
            body[field] = says;
        }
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
pub struct Fold {
    lane: Lane,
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
}

impl events::Fold for Fold {
    type Said = Event;

    fn begun(lane: Lane) -> Fold {
        Fold {
            lane,
            model: String::new(),
            response: String::new(),
            said: Vec::new(),
            forming: None,
            calls: 0,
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
        for text in thought(delta) {
            let block = Block::Reasoning {
                text: String::new(),
                sealed: None,
            };
            events.extend(self.says(Forming::Thought, block, text));
        }
        for text in said(delta) {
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
        let finished = matches!(reason, "stop" | "end" | "eos" | "tool_calls");
        if !finished && matches!(self.forming, Some(Forming::Call { .. })) {
            self.forming = None;
            self.said.pop();
        }
        self.ended()
    }

    fn reply(&mut self, reason: &str) -> Event {
        let calls = (self.said.iter()).any(|block| matches!(block, Block::ToolUse { .. }));
        let (stop, stop_details) = match (reason, calls) {
            ("length" | "model_length", _) => (Stop::MaxTokens, None),
            ("content_filter" | "sensitive", _) => (Stop::Refusal, Some(reason.to_owned())),
            ("stop" | "end" | "eos" | "tool_calls", true) => (Stop::ToolUse, None),
            ("stop" | "end" | "eos", false) => (Stop::EndTurn, None),
            _ => {
                let message = format!("the model's reply ended with {reason}");
                return Event::Failed(Failure::new(Class::Provider, message));
            }
        };
        let read = self.usage.as_ref().and_then(usage_of);
        self.used = read.map(|(usage, _)| usage);
        let model = match self.model.is_empty() {
            true => self.lane.model.clone(),
            false => self.model.clone(),
        };
        Event::Reply(Reply {
            model,
            lane: self.lane.clone(),
            said: std::mem::take(&mut self.said),
            stop,
            usage: read.map_or_else(Usage::default, |(usage, _)| usage),
            prompt: read.map(|(_, prompt)| prompt),
            context: None,
            stop_details,
        })
    }
}

fn filled(text: &Value) -> Option<&str> {
    text.as_str().filter(|text| !text.is_empty())
}

/// The parts of a content that comes as a list of them, each of a kind.
fn parts<'a>(content: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> {
    let parts = content.as_array().into_iter().flatten();
    parts.filter(move |part| part["type"] == kind)
}

/// What a delta says its model thought: in a field of its own, or as parts of its content.
fn thought(delta: &Value) -> Vec<&str> {
    let field = THOUGHT.iter().find_map(|field| filled(&delta[*field]));
    let within =
        parts(&delta["content"], "thinking").flat_map(|part| parts(&part["thinking"], "text"));
    let within = within.filter_map(|part| filled(&part["text"]));
    field.into_iter().chain(within).collect()
}

fn said(delta: &Value) -> Vec<&str> {
    let content = &delta["content"];
    let within = parts(content, "text").filter_map(|part| filled(&part["text"]));
    filled(content).into_iter().chain(within).collect()
}

fn usage_of(usage: &Value) -> Option<(Usage, u64)> {
    let prompt = usage["prompt_tokens"].as_u64()?;
    let mut cached = CACHED.iter();
    let cached = cached.find_map(|at| usage.pointer(at)?.as_u64());
    let cached = cached.unwrap_or_default();
    let usage = Usage {
        input: prompt.saturating_sub(cached),
        output: usage["completion_tokens"].as_u64().unwrap_or_default(),
        cache_read: cached,
        cache_write: 0,
    };
    Some((usage, prompt))
}

fn first_of(value: &Value) -> &Value {
    let several = value.as_array();
    several.and_then(|several| several.first()).unwrap_or(value)
}

/// What a server says went wrong.
struct Wrong {
    kind: Option<String>,
    said: Option<String>,
}

impl Wrong {
    /// It stands in `error`, as words or as a record, or is the answer itself, and either may be a list.
    fn of(value: &Value) -> Option<Wrong> {
        let value = first_of(value);
        let within = value.get("error").filter(|error| !error.is_null());
        let error = within.unwrap_or(value);
        let error = first_of(error);
        let text = |field: &str| error[field].as_str().map(str::to_owned);
        let words = || match &error["detail"] {
            Value::Null => None,
            Value::String(detail) => Some(detail.clone()),
            detail => Some(detail.to_string()),
        };
        let wrong = Wrong {
            kind: text("type").or_else(|| text("code")),
            said: (error.as_str().map(str::to_owned))
                .or_else(|| text("message"))
                .or_else(words),
        };
        (wrong.said.is_some() || within.is_some()).then_some(wrong)
    }

    /// Whether its words hold one of `words`, which are given in small letters.
    fn says(&self, words: &[&str]) -> bool {
        let said = [&self.kind, &self.said].into_iter().flatten();
        let said: Vec<String> = said.map(|said| said.to_lowercase()).collect();
        let mut words = words.iter();
        words.any(|words| said.iter().any(|said| said.contains(words)))
    }

    /// What harness can do something about, by the words the servers there are say it in: none has a kind
    /// for it that another has too.
    fn class(&self) -> Option<Class> {
        let too_long = [
            "context length",
            "context_length",
            "context size",
            "context_size",
            "context window",
            "model length",
            "prompt is too long",
            "input is too long",
            "too many tokens",
            "input tokens exceed",
            "input token count",
            "request too large",
        ];
        let sees_nothing = [
            "not a multimodal model",
            "image(s) may be provided",
            "image input",
            "image_url",
            "multimodal",
            "does not support image",
            "support vision",
        ];
        match (self.says(&too_long), self.says(&sees_nothing)) {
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
    let _ = chunk.get("error").filter(|error| !error.is_null())?;
    let wrong = Wrong::of(chunk)?;
    let message = format!("the model's reply failed as it streamed, {}", wrong.words());
    let class = wrong.class().unwrap_or(Class::Provider);
    Some(Failure::new(class, message))
}

fn wrong_in(body: &[u8]) -> Option<Wrong> {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    Wrong::of(&value)
}

/// Whether the account itself is refused. Some services answer a key they don't know as any other bad
/// request, and say so in words alone.
pub fn refuses_account(status: u16, body: &[u8]) -> bool {
    let blames_the_key = || {
        let wrong = wrong_in(body);
        wrong.is_some_and(|wrong| {
            wrong.says(&["incorrect api key", "invalid api key", "api key not valid"])
        })
    };
    status == 401 || (matches!(status, 400 | 403) && blames_the_key())
}

/// `now` is in seconds since 1970, as a failure's `reset` is.
pub fn refused(status: u16, headers: &[(String, String)], body: &[u8], now: u64) -> Failure {
    let wrong = wrong_in(body);
    let message = match (&wrong, page_words(body)) {
        (Some(wrong), _) => format!("the model's server answered {status}, {}", wrong.words()),
        (None, Some(page)) => format!("the model's server answered {status}: {page}"),
        (None, None) => format!("the model's server answered {status}"),
    };
    let after = header(headers, RETRY_AFTER).and_then(|after| after.parse::<u64>().ok());
    let class = match (status, after, wrong.as_ref().and_then(Wrong::class)) {
        (429, Some(_), _) => Class::Limited,
        (429, None, _) => Class::Overloaded,
        (_, _, Some(class)) => class,
        (500.., _, None) => Class::Overloaded,
        (_, _, None) => Class::Provider,
    };
    let waits = matches!(class, Class::Limited | Class::Overloaded);
    let reset = after.filter(|_| waits);
    Failure {
        reset: reset.map(|after| now.saturating_add(after)),
        ..Failure::new(class, message)
    }
}
