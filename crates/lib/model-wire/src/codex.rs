//! OpenAI's Responses API, under an account's base: the Codex surface a ChatGPT plan opens
//! (`/backend-api/codex`) or the public API an API key opens (`/v1`), as the harness wire: a request's body under that surface's rules, its server-sent events folded into
//! harness events, an answer that is no reply read as a failure, and a model's window.
use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::budget::{self, Window, header};
use crate::sign_in::{Entry, GRANT_HEADER, GRANT_PREFIX, Keyed, Naming, Plan, Said, Way};
use crate::{
    Block, Class, Event, Failure, Image, Lane, Message, Offered, Reply, Request, ServerTool, Shown,
    Stop, Thinking, Usage, UserBlock,
};

pub const PROVIDER: &str = "openai";
pub const INSTRUCTIONS: &str = "The developer message that opens this conversation, when there is one, carries your instructions.";
pub const RESPONSES: &str = "/responses";
pub const CLIENT_VERSION: &str = "0.177.1";
const CLIENT_VERSION_HEADER: &str = "version";
const RETRY_AFTER: &str = "retry-after";
pub const DEFAULT_IMAGE_MODEL: &str = "gpt-image-2.5-flare";
pub const NAMING: Naming = Naming {
    prefix: "gpt",
    families: &["Astra", "Sol", "Terra", "Luna"],
    family_last: true,
    dated: false,
};

pub const WAYS: &[Way] = &[
    Way {
        id: "chatgpt",
        name: Said {
            english: "ChatGPT subscription",
            korean: "ChatGPT 구독",
        },
        base: "https://chatgpt.com/backend-api/codex",
        entry: Entry::Plan(&CHATGPT),
    },
    Way {
        id: "openai-key",
        name: Said {
            english: "OpenAI API key",
            korean: "OpenAI API 키",
        },
        base: "https://api.openai.com/v1",
        entry: Entry::Key(Keyed {
            header: GRANT_HEADER,
            prefix: GRANT_PREFIX,
        }),
    },
];
const CHATGPT: Plan = Plan {
    authorize_url: "https://auth.openai.com/oauth/authorize",
    token_url: "https://auth.openai.com/oauth/token",
    client_id: "app_EMoamEEZ73f0CkXaXp7hrann",
    scopes: &["openid", "profile", "email", "offline_access"],
    redirect_uri: "http://localhost:1455/auth/callback",
    form: true,
    params: &[
        ("id_token_add_organizations", "true"),
        ("codex_cli_simplified_flow", "true"),
        ("originator", "codex_cli_rs"),
    ],
    headers: &[],
    claims: &[(
        "chatgpt-account-id",
        "/https:~1~1api.openai.com~1auth/chatgpt_account_id",
    )],
};
const FORMAT_UNASKED: &str = "png";
const SESSION_HEADERS: [&str; 3] = ["session-id", "thread-id", "x-client-request-id"];

pub fn listed() -> String {
    format!("/models?client_version={CLIENT_VERSION}")
}

pub fn client_version_headers() -> Vec<(String, String)> {
    vec![(CLIENT_VERSION_HEADER.to_owned(), CLIENT_VERSION.to_owned())]
}

pub fn offered(body: &[u8]) -> Option<Vec<Offered>> {
    let value: Value = serde_json::from_slice(body).ok()?;
    if let Some(rows) = value.get("models").and_then(Value::as_array) {
        let shown = |row: &&Value| {
            let visibility = row.get("visibility").and_then(Value::as_str);
            visibility.is_none_or(|visibility| visibility == "list")
        };
        let ranked = rows.iter().filter(shown).filter_map(|row| {
            let id = row.get("slug")?.as_str()?.to_owned();
            let name = row.get("display_name").and_then(Value::as_str);
            let name = name.unwrap_or(&id).to_owned();
            let priority = row.get("priority").and_then(Value::as_i64);
            Some(Offered {
                id,
                name,
                priority,
                draws: false,
            })
        });
        let mut ranked: Vec<Offered> = ranked.collect();
        ranked.sort_by_key(|offered| offered.priority.unwrap_or(i64::MAX));
        return Some(ranked);
    }
    let rows = value.get("data")?.as_array()?;
    let offered = rows.iter().filter_map(|row| {
        let id = row.get("id")?.as_str()?.to_owned();
        Some(Offered {
            name: id.clone(),
            id,
            priority: None,
            draws: false,
        })
    });
    Some(offered.collect())
}

pub fn headers(request: &Request) -> Vec<(String, String)> {
    let fixed = [
        ("content-type", "application/json"),
        ("accept", "text/event-stream"),
        ("openai-beta", "responses=experimental"),
    ];
    let fixed = fixed
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let session = request.cache_key.iter().flat_map(|key| {
        SESSION_HEADERS
            .iter()
            .map(move |name| ((*name).to_owned(), key.clone()))
    });
    fixed
        .chain(client_version_headers())
        .chain(session)
        .collect()
}

fn effort(thinking: Thinking) -> &'static str {
    match thinking {
        Thinking::Off => "minimal",
        Thinking::Low => "low",
        Thinking::Medium => "medium",
        Thinking::High => "high",
        Thinking::Xhigh => "xhigh",
        Thinking::Max => "max",
    }
}

fn input_text(text: &str) -> Value {
    json!({ "type": "input_text", "text": text })
}

fn data_url(media: &str, data: &str) -> String {
    format!("data:{media};base64,{data}")
}

fn input_image(media: &str, data: &str) -> Value {
    let url = data_url(media, data);
    match media {
        crate::PDF => {
            json!({ "type": "input_file", "filename": "document.pdf", "file_data": url })
        }
        _ => json!({ "type": "input_image", "image_url": url }),
    }
}

fn media_of(format: &str) -> String {
    match format {
        "svg" => "image/svg+xml".to_owned(),
        other => format!("image/{other}"),
    }
}

fn said(role: &str, content: Vec<Value>) -> Option<Value> {
    (!content.is_empty()).then(|| json!({ "type": "message", "role": role, "content": content }))
}

fn assistant_text(text: &str, citations: &[String]) -> Option<Value> {
    let annotations: Vec<Value> = citations
        .iter()
        .filter_map(|citation| serde_json::from_str(citation).ok())
        .collect();
    let mut content =
        vec![json!({ "type": "output_text", "text": text, "annotations": annotations })];
    let sources = cited_lines(text, citations)
        .into_iter()
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    if !sources.is_empty() {
        content.push(json!({ "type": "output_text", "text": sources, "annotations": [] }));
    }
    (!text.is_empty())
        .then(|| said("assistant", content))
        .flatten()
}

fn image_tool(image: &Image) -> Value {
    let format = image.output_format.as_deref().unwrap_or(FORMAT_UNASKED);
    let mut tool = json!({
        "type": "image_generation",
        "model": image.model.as_deref().unwrap_or(DEFAULT_IMAGE_MODEL),
        "output_format": format,
    });
    let asked = [
        ("size", &image.size),
        ("quality", &image.quality),
        ("background", &image.background),
        ("action", &image.action),
        ("moderation", &image.moderation),
        ("input_fidelity", &image.input_fidelity),
    ];
    for (key, value) in asked {
        if let Some(value) = value {
            tool[key] = json!(value);
        }
    }
    if let Some(compression) = image.output_compression {
        tool["output_compression"] = json!(compression);
    }
    if let Some(mask) = &image.input_image_mask {
        tool["input_image_mask"] = json!({ "image_url": data_url(&mask.media, &mask.data) });
    }
    tool
}

pub fn body(request: &Request) -> Value {
    let request = &crate::fit::fit(request, PROVIDER);
    let mut input: Vec<Value> = Vec::new();
    let system: Vec<Value> = request.system.iter().map(|text| input_text(text)).collect();
    input.extend(said("developer", system));
    for message in &request.messages {
        match message {
            Message::User { blocks } => user(&mut input, blocks),
            Message::Assistant { blocks, .. } => assistant(&mut input, blocks),
        }
    }
    let mut tools: Vec<Value> = request
        .tools
        .iter()
        .map(|tool| {
            json!({
                "type": "function",
                "name": tool.name,
                "description": tool.description,
                "parameters": tool.schema,
                "strict": false,
            })
        })
        .collect();
    tools.extend(request.server_tools.iter().filter_map(|tool| match tool {
        ServerTool::WebSearch => Some(json!({ "type": "web_search" })),
        ServerTool::WebFetch => None,
        ServerTool::ImageGeneration(image) => Some(image_tool(image)),
    }));
    let mut body = json!({
        "model": request.model,
        "instructions": INSTRUCTIONS,
        "input": input,
        "tools": tools,
        "tool_choice": "auto",
        "parallel_tool_calls": true,
        "include": ["reasoning.encrypted_content"],
        "store": false,
        "stream": true,
    });
    if let Some(thinking) = request.thinking {
        body["reasoning"] = json!({ "effort": effort(thinking), "summary": "auto" });
    }
    if let Some(key) = &request.cache_key {
        body["prompt_cache_key"] = json!(key);
    }
    body
}

fn user(input: &mut Vec<Value>, blocks: &[UserBlock]) {
    let mut content: Vec<Value> = Vec::new();
    for block in blocks {
        match block {
            UserBlock::Text { text } => content.push(input_text(text)),
            UserBlock::Image { media, data } => content.push(input_image(media, data)),
            UserBlock::SealedImage { .. } | UserBlock::Kept { .. } | UserBlock::Tools { .. } => {}
            UserBlock::Result {
                call,
                content: shown,
                ..
            } => {
                let text: Vec<&str> = shown
                    .iter()
                    .filter_map(|shown| match shown {
                        Shown::Text { text } => Some(text.as_str()),
                        Shown::Image { .. } | Shown::SealedImage { .. } | Shown::Kept { .. } => {
                            None
                        }
                    })
                    .collect();
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": call,
                    "output": text.join("\n"),
                }));
                let images = shown.iter().filter_map(|shown| match shown {
                    Shown::Image { media, data } => Some(input_image(media, data)),
                    Shown::Text { .. } | Shown::SealedImage { .. } | Shown::Kept { .. } => None,
                });
                content.extend(images);
            }
        }
    }
    input.extend(said("user", content));
}

fn assistant(input: &mut Vec<Value>, blocks: &[Block]) {
    for block in blocks {
        let item = match block {
            Block::Text { text, citations } => assistant_text(text, citations),
            Block::Summary { text, .. } => assistant_text(text, &[]),
            Block::Reasoning { sealed, .. } => sealed
                .as_deref()
                .and_then(|item| serde_json::from_str(item).ok()),
            Block::ToolUse { id, name, input } => Some(json!({
                "type": "function_call",
                "call_id": id,
                "name": name,
                "arguments": input,
            })),
            Block::ServerToolResult { sealed } => serde_json::from_str::<Value>(sealed)
                .ok()
                .filter(|item| item["type"] == "web_search_call"),
            Block::Redacted { .. }
            | Block::ServerToolUse { .. }
            | Block::Image { .. }
            | Block::Kept { .. }
            | Block::Undrawn { .. }
            | Block::Unknown => None,
        };
        input.extend(item);
    }
}

fn text_of(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn image_media(item: &Value) -> String {
    media_of(item["output_format"].as_str().unwrap_or(FORMAT_UNASKED))
}

// a call with a picture drew it whatever its status says, which stays `generating` on some
fn image_call(item: &Value) -> Block {
    let data = text_of(item, "result");
    if !data.is_empty() {
        return Block::Image {
            media: image_media(item),
            data,
            revised_prompt: text_of(item, "revised_prompt"),
        };
    }
    let error = &item["error"];
    if error.is_object() {
        return Block::Undrawn {
            class: class_said(error),
            message: words_of(error),
        };
    }
    let status = item["status"].as_str().unwrap_or("missing");
    Block::Undrawn {
        class: Class::Provider,
        message: format!("the image call's status is {status}, with no reason given"),
    }
}

fn read_item(item: &Value) -> Option<Block> {
    match item["type"].as_str()? {
        "message" => {
            let mut text = String::new();
            let mut citations = Vec::new();
            for part in item["content"].as_array().into_iter().flatten() {
                match part["type"].as_str() {
                    Some("output_text") => {
                        let offset = text.chars().count() as u64;
                        for annotation in part["annotations"].as_array().into_iter().flatten() {
                            let mut annotation = annotation.clone();
                            for key in ["start_index", "end_index"] {
                                if let Some(index) = annotation[key].as_u64() {
                                    annotation[key] = json!(index + offset);
                                }
                            }
                            citations.push(annotation.to_string());
                        }
                        text.push_str(&text_of(part, "text"));
                    }
                    Some("refusal") => text.push_str(&text_of(part, "refusal")),
                    _ => {}
                }
            }
            Some(Block::Text { text, citations })
        }
        "web_search_call" => Some(Block::ServerToolResult {
            sealed: item.to_string(),
        }),
        "image_generation_call" => Some(image_call(item)),
        "function_call" => Some(Block::ToolUse {
            id: text_of(item, "call_id"),
            name: text_of(item, "name"),
            input: text_of(item, "arguments"),
        }),
        "reasoning" => {
            let text: Vec<String> = item["summary"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|part| text_of(part, "text"))
                .collect();
            let sealed = item["encrypted_content"].as_str();
            let sealed = sealed.filter(|sealed| !sealed.is_empty());
            Some(Block::Reasoning {
                text: text.join("\n\n"),
                sealed: sealed.map(|_| item.to_string()),
            })
        }
        _ => None,
    }
}

fn cited_lines(text: &str, citations: &[String]) -> Vec<String> {
    let mut lines = vec![text.to_owned()];
    for citation in citations {
        let Ok(value) = serde_json::from_str::<Value>(citation) else {
            continue;
        };
        let (title, url) = (text_of(&value, "title"), text_of(&value, "url"));
        let source = format!("{title} {url}").trim().to_owned();
        let new_source = !url.is_empty() && !lines.contains(&source);
        if new_source {
            lines.push(source);
        }
    }
    lines
}

pub fn plain(block: &Block) -> Option<String> {
    let text = match block {
        Block::Text { text, citations } => cited_lines(text, citations).join("\n"),
        Block::ServerToolResult { sealed } => {
            let item: Value = serde_json::from_str(sealed).ok()?;
            if item["type"] != "web_search_call" {
                return None;
            }
            format!("[web_search {}]", item["action"])
        }
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn streamable(block: &Block) -> Option<&str> {
    match block {
        Block::Text { text, .. } | Block::Reasoning { text, .. } => Some(text),
        Block::ToolUse { input, .. } => Some(input),
        _ => None,
    }
}

fn refuses(item: &Value) -> bool {
    let mut parts = item["content"].as_array().into_iter().flatten();
    parts.any(|part| part["type"] == "refusal")
}

fn opened_item(item: &Value) -> Option<Block> {
    let block = read_item(item)?;
    Some(match block {
        Block::Text { .. } => Block::Text {
            text: String::new(),
            citations: Vec::new(),
        },
        Block::ToolUse { id, name, .. } => Block::ToolUse {
            id,
            name,
            input: String::new(),
        },
        Block::Reasoning { .. } => Block::Reasoning {
            text: String::new(),
            sealed: None,
        },
        Block::Image { .. } | Block::Undrawn { .. } => Block::Image {
            media: image_media(item),
            data: String::new(),
            revised_prompt: String::new(),
        },
        other => other,
    })
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fold {
    reported_usage: Option<Usage>,
    asked: String,
    model: String,
    places: BTreeMap<u64, u64>,
    streamed: BTreeMap<u64, String>,
    done: BTreeMap<u64, Block>,
    summaries: BTreeMap<u64, u64>,
    events: u64,
    refused: bool,
    ended: bool,
}

impl Fold {
    pub fn new(asked: &str) -> Fold {
        Fold {
            reported_usage: None,
            asked: asked.to_owned(),
            model: String::new(),
            places: BTreeMap::new(),
            streamed: BTreeMap::new(),
            done: BTreeMap::new(),
            summaries: BTreeMap::new(),
            events: 0,
            refused: false,
            ended: false,
        }
    }

    pub fn reported_usage(&self) -> Option<Usage> {
        self.reported_usage
    }

    pub fn event(&mut self, data: &str) -> Vec<Event> {
        if self.ended {
            return Vec::new();
        }
        self.events += 1;
        let events = self.read(data);
        self.ended = events.iter().any(Event::ends);
        events
    }

    pub fn end(&mut self) -> Option<Event> {
        if self.ended {
            return None;
        }
        self.ended = true;
        let message = format!(
            "the model's reply ended after {} events, before the model finished it",
            self.events
        );
        Some(Event::Failed(Failure::new(Class::Dropped, message)))
    }

    fn read(&mut self, data: &str) -> Vec<Event> {
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            let message = format!("event {} is not JSON", self.events);
            return vec![Event::Failed(Failure::new(Class::Wire, message))];
        };
        let output = event["output_index"].as_u64().unwrap_or_default();
        match event["type"].as_str().unwrap_or_default() {
            "response.created" | "response.in_progress" => {
                self.model = text_of(&event["response"], "model");
                Vec::new()
            }
            "response.output_item.added" => self.added(output, &event["item"]),
            "response.output_text.delta" | "response.function_call_arguments.delta" => {
                self.delta(output, &event["delta"])
            }
            "response.reasoning_summary_text.delta" => {
                let part = event["summary_index"].as_u64().unwrap_or_default();
                let seen = self.summaries.entry(output).or_insert(part);
                let mut events = Vec::new();
                if *seen != part {
                    *seen = part;
                    events.extend(self.delta(output, &json!("\n\n")));
                }
                events.extend(self.delta(output, &event["delta"]));
                events
            }
            "response.refusal.delta" => {
                self.refused = true;
                self.delta(output, &event["delta"])
            }
            "response.refusal.done" => {
                self.refused = true;
                Vec::new()
            }
            "response.output_item.done" => self.item_done(output, &event["item"]),
            "response.completed" => vec![self.completed(&event["response"])],
            "response.incomplete" => vec![self.incomplete(&event["response"])],
            "response.failed" => vec![Event::Failed(failed(&event["response"]["error"]))],
            "error" => {
                let error = event
                    .get("error")
                    .filter(|error| error.is_object())
                    .unwrap_or(&event);
                vec![Event::Failed(failed(error))]
            }
            _ => Vec::new(),
        }
    }

    fn added(&mut self, output: u64, item: &Value) -> Vec<Event> {
        let Some(block) = opened_item(item) else {
            return Vec::new();
        };
        let index = self.places.len() as u64;
        self.places.insert(output, index);
        vec![Event::Block { index, block }]
    }

    fn delta(&mut self, output: u64, delta: &Value) -> Vec<Event> {
        let Some(index) = self.places.get(&output).copied() else {
            return Vec::new();
        };
        let text = delta.as_str().unwrap_or_default().to_owned();
        self.streamed.entry(index).or_default().push_str(&text);
        vec![Event::Delta { index, text }]
    }

    fn item_done(&mut self, output: u64, item: &Value) -> Vec<Event> {
        let (Some(index), Some(block)) = (self.places.get(&output).copied(), read_item(item))
        else {
            return Vec::new();
        };
        self.refused |= refuses(item);
        let streamed = self.streamed.remove(&index).unwrap_or_default();
        let rest = streamable(&block)
            .and_then(|whole| whole.strip_prefix(streamed.as_str()))
            .filter(|rest| !rest.is_empty())
            .map(|rest| Event::Delta {
                index,
                text: rest.to_owned(),
            });
        self.done.insert(index, block);
        rest.into_iter().chain([Event::End { index }]).collect()
    }

    fn said(&mut self) -> Vec<Block> {
        std::mem::take(&mut self.done).into_values().collect()
    }

    fn reply(&mut self, response: &Value, stop: Stop, stop_details: Option<&str>) -> Event {
        let said = self.said();
        let model = match text_of(response, "model") {
            model if model.is_empty() => self.model.clone(),
            model => model,
        };
        let (usage, prompt) = usage_of(&response["usage"]);
        let complete = response["usage"]["input_tokens"]
            .as_u64()
            .zip(response["usage"]["output_tokens"].as_u64())
            .is_some();
        self.reported_usage = complete.then_some(usage);
        Event::Reply(Reply {
            model,
            lane: Lane::of(PROVIDER, &self.asked),
            said,
            stop,
            usage,
            prompt,
            context: None,
            stop_details: stop_details.map(str::to_owned),
        })
    }

    fn completed(&mut self, response: &Value) -> Event {
        let calls = self
            .done
            .values()
            .any(|block| matches!(block, Block::ToolUse { .. }));
        let stop = match (calls, self.refused) {
            (true, _) => Stop::ToolUse,
            (false, true) => Stop::Refusal,
            (false, false) => Stop::EndTurn,
        };
        self.reply(response, stop, None)
    }

    fn incomplete(&mut self, response: &Value) -> Event {
        match response["incomplete_details"]["reason"].as_str() {
            Some("max_output_tokens") => self.reply(response, Stop::MaxTokens, None),
            Some(reason @ "content_filter") => self.reply(response, Stop::Refusal, Some(reason)),
            reason => {
                let message = format!(
                    "the model's reply ended incomplete: {}",
                    reason.unwrap_or("no reason given")
                );
                Event::Failed(Failure::new(Class::Provider, message))
            }
        }
    }
}

fn usage_of(value: &Value) -> (Usage, Option<u64>) {
    let input = value["input_tokens"].as_u64();
    let cached = value["input_tokens_details"]["cached_tokens"]
        .as_u64()
        .unwrap_or_default();
    let usage = Usage {
        input: input.unwrap_or_default().saturating_sub(cached),
        output: value["output_tokens"].as_u64().unwrap_or_default(),
        cache_read: cached,
        cache_write: 0,
    };
    (usage, input)
}

fn class_of(code: &str) -> Class {
    match code {
        "context_length_exceeded" => Class::Overflow,
        "rate_limit_exceeded" | "usage_limit_reached" => Class::Limited,
        "server_error" | "server_is_overloaded" | "slow_down" => Class::Overloaded,
        "invalid_image" | "image_too_large" | "image_content_policy_violation" => Class::Pictures,
        _ => Class::Provider,
    }
}

const REFUSED_WORDS: [&str; 2] = ["invalid_prompt", "moderation_blocked"];
const REFUSED_DRAWING: &str = "image_generation_user_error";

fn code_of(error: &Value) -> &str {
    let code = error["code"].as_str().or_else(|| error["type"].as_str());
    code.unwrap_or("error")
}

fn refuses_the_words(error: &Value) -> bool {
    REFUSED_WORDS.contains(&code_of(error)) || error["type"] == REFUSED_DRAWING
}

fn class_said(error: &Value) -> Class {
    match class_of(code_of(error)) {
        Class::Provider if crate::blames_a_pdf(&text_of(error, "message")) => Class::Pictures,
        Class::Provider if refuses_the_words(error) => Class::Refused,
        class => class,
    }
}

fn moderation_of(error: &Value) -> String {
    let details = &error["moderation_details"];
    match details.is_object() {
        true => format!(" (moderation_details {details})"),
        false => String::new(),
    }
}

fn words_of(error: &Value) -> String {
    let (code, message) = (code_of(error), text_of(error, "message"));
    format!("{code}: {message}{}", moderation_of(error))
}

fn failed(error: &Value) -> Failure {
    let words = words_of(error);
    let message = format!("the model's reply failed as it streamed, {words}");
    Failure::new(class_said(error), message)
}

struct Period {
    family: String,
    place: &'static str,
    used: String,
    reset: Option<u64>,
    minutes: Option<u64>,
}

fn periods(headers: &[(String, String)]) -> Vec<Period> {
    let mut families = Vec::new();
    for (key, _) in headers {
        let key = key.to_ascii_lowercase();
        let Some(named) = key.strip_prefix("x-") else {
            continue;
        };
        let family = named
            .strip_suffix("-primary-used-percent")
            .or_else(|| named.strip_suffix("-secondary-used-percent"));
        let Some(family) = family else { continue };
        let new = !family.is_empty() && !families.iter().any(|known| known == family);
        if new {
            families.push(family.to_owned());
        }
    }
    let mut periods = Vec::new();
    for family in families {
        for place in ["primary", "secondary"] {
            let named = |part: &str| header(headers, &format!("x-{family}-{place}-{part}"));
            let Some(used) = named("used-percent").and_then(budget::percent) else {
                continue;
            };
            periods.push(Period {
                family: family.clone(),
                place,
                used,
                reset: named("reset-at").and_then(|value| value.parse().ok()),
                minutes: named("window-minutes").and_then(|value| value.parse().ok()),
            });
        }
    }
    periods
}

pub fn usage_windows(headers: &[(String, String)]) -> Vec<Window> {
    periods(headers)
        .into_iter()
        .map(|period| {
            let length = period.minutes.and_then(budget::period);
            let name = match (period.family.as_str(), length) {
                ("codex", Some(length)) => length,
                (family, Some(length)) => format!("{family}/{length}"),
                (family, None) => format!("{family}/{}", period.place),
            };
            Window {
                name,
                used: period.used,
                reset: period.reset.unwrap_or_default(),
            }
        })
        .collect()
}

fn spent(window: &Window) -> bool {
    let share = window.used.parse::<f64>();
    share.is_ok_and(|share| share >= 1.0)
}

pub fn windows(headers: &[(String, String)]) -> Vec<Window> {
    periods(headers)
        .into_iter()
        .filter_map(|period| {
            let length = budget::named(period.minutes?);
            let name = match period.family.as_str() {
                "codex" => length,
                family => format!("{family}_{length}"),
            };
            Some(Window {
                name,
                used: period.used,
                reset: period.reset?,
            })
        })
        .collect()
}

pub fn refuses_account(status: u16) -> bool {
    status == 401
}

pub fn refused(status: u16, headers: &[(String, String)], body: &[u8], now: u64) -> Failure {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let error = &value["error"];
    let code = error["code"].as_str().or_else(|| error["type"].as_str());
    let said = error["message"]
        .as_str()
        .or_else(|| error.as_str())
        .or_else(|| value["message"].as_str())
        .or_else(|| value["detail"].as_str())
        .or_else(|| value["detail"]["message"].as_str());
    let keys: Vec<&str> = value
        .as_object()
        .into_iter()
        .flat_map(|fields| fields.keys().map(String::as_str))
        .collect();
    let message = match (code, said) {
        (Some(code), Some(said)) => {
            let moderation = moderation_of(error);
            format!("the model answered {status}, {code}: {said}{moderation}")
        }
        (None, Some(said)) => format!("the model answered {status}: {said}"),
        (Some(code), None) => format!("the model answered {status}, {code}"),
        _ if !keys.is_empty() => {
            let keys = keys.join(", ");
            format!("the model answered {status} in JSON of keys {keys}")
        }
        _ => match crate::page_words(body) {
            Some(page) if value.is_null() => format!("the model answered {status}: {page}"),
            _ => format!("the model answered {status}"),
        },
    };
    let names_the_input = error["param"]
        .as_str()
        .is_some_and(|param| param.starts_with("input"));
    let blames_the_words = names_the_input || refuses_the_words(error);
    let class = match (status, code) {
        (_, Some(code)) if class_of(code) != Class::Provider => class_of(code),
        (413, _) => Class::Pictures,
        (400, _) if said.is_some_and(crate::blames_a_pdf) => Class::Pictures,
        (400, _) if blames_the_words => Class::Refused,
        (429, _) => Class::Limited,
        (500.., _) => Class::Overloaded,
        _ => Class::Provider,
    };
    let after = header(headers, RETRY_AFTER).and_then(|value| value.parse::<u64>().ok());
    let after = after.map(|after| now.saturating_add(after));
    let hit = usage_windows(headers)
        .into_iter()
        .filter(spent)
        .max_by_key(|window| window.reset);
    let (limit, reset) = match class {
        Class::Limited => {
            let window_reset = hit.as_ref().map(|window| window.reset);
            let reset = error["resets_at"]
                .as_u64()
                .or(window_reset.filter(|at| *at > 0));
            (hit.map(|window| window.name), reset.or(after))
        }
        Class::Overloaded => (None, after),
        _ => (None, None),
    };
    Failure {
        class,
        message,
        reset,
        limit,
    }
}
