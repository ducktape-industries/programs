//! Google's Gemini API (`generateContent` under `https://generativelanguage.googleapis.com/v1beta`,
//! an API key in `x-goog-api-key`) as the harness wire: a request's body, its streamed chunks folded
//! into harness events, an answer that is no reply read as a failure, a model's window and the list.
use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::sign_in::{Entry, Keyed, Plan, Said, Way};

use crate::{
    Block, Class, Event, Failure, Lane, Message, Model, Offered, Reply, Request, ServerTool, Shown,
    Stop, Thinking, Usage, UserBlock,
};

pub const PROVIDER: &str = "google";
pub const HOST: &str = "generativelanguage.googleapis.com";
pub const BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const KEY_HEADER: &str = "x-goog-api-key";
const ULTRA_QUOTA: &str = "https://www.googleapis.com/auth/generative-language.peruserquota";
pub const WAYS: &[Way] = &[
    Way {
        id: "gemini-key",
        name: Said {
            english: "Gemini API key",
            korean: "Gemini API 키",
        },
        base: BASE,
        entry: Entry::Key(Keyed {
            header: KEY_HEADER,
            prefix: "",
        }),
    },
    Way {
        id: "google-ai-ultra",
        name: Said {
            english: "Google AI Ultra plan",
            korean: "Google AI Ultra 요금제",
        },
        base: BASE,
        entry: Entry::Plan(&GOOGLE_AI_ULTRA),
    },
];
const GOOGLE_AI_ULTRA: Plan = Plan {
    authorize_url: "https://accounts.google.com/o/oauth2/v2/auth",
    token_url: "https://oauth2.googleapis.com/token",
    client_id: "1023131902207-qip7ip8p3hl0hi4cptjkv2dkigkt03om.apps.googleusercontent.com",
    client_secret: Some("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"),
    scopes: &["openid", "email", "profile", ULTRA_QUOTA],
    redirect_uri: "http://127.0.0.1:1457/oauth2callback",
    form: true,
    params: &[],
    bound: true,
    issuers: &["https://accounts.google.com", "accounts.google.com"],
    granted: Some(ULTRA_QUOTA),
    headers: &[],
    claims: &[],
    terms: Some(Said {
        english: "Requests on a Google AI Ultra plan follow Google's Unpaid Services terms: Google may log and review prompts and responses.",
        korean: "Google AI Ultra 요금제로 보낸 요청에는 Google의 무료 서비스 약관이 적용됩니다. 보낸 말과 받은 답을 Google이 기록하고 검토할 수 있습니다.",
    }),
};
pub const LISTED: &str = "/models?pageSize=1000";
pub const DEFAULT_IMAGE_MODEL: &str = "gemini-nano-banana-3";
pub const SKIP_SIGNATURE: &str = "skip_thought_signature_validator";
pub const MADE_ID: &str = "gemini-call-";
const RETRY_AFTER: &str = "retry-after";
const SERVER_PARTS: [&str; 4] = [
    "toolCall",
    "toolResponse",
    "executableCode",
    "codeExecutionResult",
];
const REFUSALS: [&str; 9] = [
    "SAFETY",
    "RECITATION",
    "LANGUAGE",
    "BLOCKLIST",
    "PROHIBITED_CONTENT",
    "SPII",
    "IMAGE_SAFETY",
    "IMAGE_PROHIBITED_CONTENT",
    "IMAGE_RECITATION",
];

pub(crate) fn bare(model: &str) -> &str {
    model.strip_prefix("models/").unwrap_or(model)
}

pub(crate) fn draws_model(id: &str) -> bool {
    id.contains("nano-banana") || id.contains("image")
}

fn image_block(media: Option<&str>, data: Option<&str>) -> Option<Result<Block, Failure>> {
    let data = data.filter(|data| !data.is_empty())?;
    let Some(media) = media.filter(|media| !media.is_empty()) else {
        return Some(Err(Failure::new(
            Class::Wire,
            "the model's image part named no media type",
        )));
    };
    Some(Ok(Block::Image {
        media: media.to_owned(),
        data: data.to_owned(),
        revised_prompt: String::new(),
    }))
}

fn image_size(size: Option<&str>) -> Option<String> {
    let size = size?;
    match size.to_ascii_uppercase().as_str() {
        "1K" | "2K" | "4K" | "8K" => Some(size.to_ascii_uppercase()),
        _ => None,
    }
}

fn image_aspect_ratio(aspect_ratio: Option<&str>, size: Option<&str>) -> Option<String> {
    if let Some(ratio) = aspect_ratio.filter(|ratio| !ratio.is_empty()) {
        return Some(ratio.to_owned());
    }
    match size? {
        "1024x1024" => Some("1:1".to_owned()),
        "1024x1536" => Some("2:3".to_owned()),
        "1536x1024" => Some("3:2".to_owned()),
        _ => None,
    }
}

pub fn turn_path(model: &str) -> String {
    format!("/models/{}:streamGenerateContent?alt=sse", bare(model))
}

pub fn model_path(name: &str) -> String {
    format!("/models/{}", bare(name))
}

pub fn headers() -> Vec<(String, String)> {
    vec![("content-type".to_owned(), "application/json".to_owned())]
}

pub fn offered(body: &[u8]) -> Option<Vec<Offered>> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let rows = value.get("models")?.as_array()?;
    let generates = |row: &&Value| {
        let methods = row["supportedGenerationMethods"].as_array();
        methods.is_none_or(|methods| methods.iter().any(|method| method == "generateContent"))
    };
    let offered = rows.iter().filter(generates).filter_map(|row| {
        let id = bare(row.get("name")?.as_str()?).to_owned();
        let name = row["displayName"].as_str().unwrap_or(&id).to_owned();
        let draws = draws_model(&id);
        Some(Offered {
            id,
            name,
            priority: None,
            draws,
        })
    });
    Some(offered.collect())
}

pub fn model(
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    now: u64,
) -> Result<Model, Failure> {
    if status != 200 {
        return Err(refused(status, headers, body, now));
    }
    let value: Value = serde_json::from_slice(body).map_err(|error| {
        Failure::new(
            Class::Wire,
            format!("the model's answer is not JSON: {error}"),
        )
    })?;
    let window = value["inputTokenLimit"]
        .as_u64()
        .filter(|tokens| *tokens > 0);
    Ok(Model {
        provider: PROVIDER.to_owned(),
        window,
        pictures: None,
    })
}

pub(crate) fn level(thinking: Thinking) -> &'static str {
    match thinking {
        Thinking::Off | Thinking::Low => "low",
        Thinking::Medium => "medium",
        Thinking::High | Thinking::Xhigh | Thinking::Max => "high",
    }
}

fn inline(media: &str, data: &str) -> Value {
    json!({ "inlineData": { "mimeType": media, "data": data } })
}

pub(crate) fn signature_of(sealed: &str) -> Option<String> {
    let value: Value = serde_json::from_str(sealed).ok()?;
    value["thoughtSignature"].as_str().map(str::to_owned)
}

pub fn sealed_signature(signature: &str) -> Block {
    Block::Reasoning {
        text: String::new(),
        sealed: Some(json!({ "thoughtSignature": signature }).to_string()),
    }
}

fn signed(mut part: Value, signature: Option<String>) -> Value {
    if let Some(signature) = signature {
        part["thoughtSignature"] = json!(signature);
    }
    part
}

fn server_part(sealed: &str) -> Option<Value> {
    let part: Value = serde_json::from_str(sealed).ok()?;
    let is_server_part = SERVER_PARTS.iter().any(|key| part.get(key).is_some());
    is_server_part.then_some(part)
}

fn call_names(request: &Request) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for message in &request.messages {
        let Message::Assistant { blocks, .. } = message else {
            continue;
        };
        for block in blocks {
            if let Block::ToolUse { id, name, .. } = block {
                names.insert(id.clone(), name.clone());
            }
        }
    }
    names
}

fn with_id(mut fields: Value, id: &str) -> Value {
    if !id.starts_with(MADE_ID) {
        fields["id"] = json!(id);
    }
    fields
}

fn user_parts(blocks: &[UserBlock], names: &BTreeMap<String, String>) -> Vec<Value> {
    let mut answers = Vec::new();
    let mut rest = Vec::new();
    for block in blocks {
        match block {
            UserBlock::Text { text } if !text.is_empty() => rest.push(json!({ "text": text })),
            UserBlock::Text { .. } | UserBlock::SealedImage { .. } | UserBlock::Tools { .. } => {}
            UserBlock::Image { media, data } => rest.push(inline(media, data)),
            UserBlock::Result {
                call,
                failed,
                content,
            } => {
                let mut text = Vec::new();
                for shown in content {
                    match shown {
                        Shown::Text { text: said } => text.push(said.as_str()),
                        Shown::Image { media, data } => rest.push(inline(media, data)),
                        Shown::SealedImage { .. } => {}
                    }
                }
                let key = match failed {
                    true => "error",
                    false => "output",
                };
                let name = names.get(call).map_or("tool", String::as_str);
                let response = json!({ "name": name, "response": { key: text.join("\n") } });
                answers.push(json!({ "functionResponse": with_id(response, call) }));
            }
        }
    }
    answers.into_iter().chain(rest).collect()
}

fn model_parts(blocks: &[Block]) -> Vec<Value> {
    let mut parts = Vec::new();
    let mut pending: Option<String> = None;
    let alone = |signature: String| json!({ "text": "", "thoughtSignature": signature });
    for block in blocks {
        match block {
            Block::Reasoning {
                sealed: Some(sealed),
                ..
            } => {
                let carried = signature_of(sealed).and_then(|signature| pending.replace(signature));
                parts.extend(carried.map(alone));
            }
            Block::Text { text, .. } | Block::Summary { text, .. } if !text.is_empty() => {
                parts.push(signed(json!({ "text": text }), pending.take()));
            }
            Block::ToolUse { id, name, input } => {
                let args: Value = serde_json::from_str(input)
                    .ok()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({}));
                let call = with_id(json!({ "name": name, "args": args }), id);
                parts.push(signed(json!({ "functionCall": call }), pending.take()));
            }
            Block::ServerToolResult { sealed } => {
                if let Some(part) = server_part(sealed) {
                    parts.extend(pending.take().map(alone));
                    parts.push(part);
                }
            }
            _ => {}
        }
    }
    parts.extend(pending.map(alone));
    let calls = || {
        parts
            .iter()
            .filter(|part| part.get("functionCall").is_some())
    };
    let unsigned = !calls().any(|part| part.get("thoughtSignature").is_some());
    let first_call = parts
        .iter()
        .position(|part| part.get("functionCall").is_some());
    if let (true, Some(first)) = (unsigned, first_call) {
        parts[first]["thoughtSignature"] = json!(SKIP_SIGNATURE);
    }
    parts
}

fn push_content(contents: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    let same_role = contents
        .last()
        .is_some_and(|content| content["role"] == role);
    match (same_role, contents.last_mut()) {
        (true, Some(content)) => {
            if let Some(held) = content["parts"].as_array_mut() {
                held.extend(parts);
            }
        }
        _ => contents.push(json!({ "role": role, "parts": parts })),
    }
}

pub fn body(request: &Request) -> Value {
    let request = &crate::fit::fit(request, PROVIDER);
    let names = call_names(request);
    let mut contents = Vec::new();
    for message in &request.messages {
        match message {
            Message::User { blocks } => {
                push_content(&mut contents, "user", user_parts(blocks, &names))
            }
            Message::Assistant { blocks, .. } => {
                push_content(&mut contents, "model", model_parts(blocks))
            }
        }
    }
    let mut thinking = json!({ "includeThoughts": true });
    if let Some(asked) = request.thinking {
        thinking["thinkingLevel"] = json!(level(asked));
    }
    let image_asked = request.server_tools.iter().find_map(|tool| match tool {
        ServerTool::ImageGeneration(image) => Some(image.as_ref()),
        _ => None,
    });
    if let Some(mask) = image_asked.and_then(|image| image.input_image_mask.as_ref()) {
        let base_part = contents
            .last_mut()
            .filter(|content| content["role"] == "user")
            .and_then(|content| content["parts"].as_array_mut())
            .and_then(|parts| {
                parts
                    .iter_mut()
                    .find(|part| part.get("inlineData").is_some())
            });
        if let Some(base) = base_part {
            base["imageMetadata"] = json!({ "referenceType": "BASE_IMAGE" });
        }
        push_content(
            &mut contents,
            "user",
            vec![json!({
                "inlineData": { "mimeType": mask.media, "data": mask.data },
                "imageMetadata": { "referenceType": "MASK" },
            })],
        );
    }
    let mut generation = json!({ "thinkingConfig": thinking });
    if request.max_tokens > 0 {
        generation["maxOutputTokens"] = json!(request.max_tokens);
    }
    if let Some(asked) = image_asked {
        generation["responseModalities"] = json!(["IMAGE", "TEXT"]);
        let mut image_config = serde_json::Map::new();
        if let Some(ratio) =
            image_aspect_ratio(asked.aspect_ratio.as_deref(), asked.size.as_deref())
        {
            image_config.insert("aspectRatio".to_owned(), json!(ratio));
        }
        if let Some(size) = image_size(asked.size.as_deref()) {
            image_config.insert("imageSize".to_owned(), json!(size));
        }
        if let Some(background) = &asked.background {
            image_config.insert(
                "background".to_owned(),
                json!(background.to_ascii_uppercase()),
            );
        }
        if !image_config.is_empty() {
            generation["imageConfig"] = Value::Object(image_config);
        }
    }
    let mut body = json!({
        "contents": contents,
        "generationConfig": generation,
    });
    let system: Vec<Value> = request
        .system
        .iter()
        .filter(|text| !text.is_empty())
        .map(|text| json!({ "text": text }))
        .collect();
    if !system.is_empty() {
        body["systemInstruction"] = json!({ "parts": system });
    }
    let mut tools = Vec::new();
    if !request.tools.is_empty() {
        let declared: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "parametersJsonSchema": tool.schema,
                })
            })
            .collect();
        tools.push(json!({ "functionDeclarations": declared }));
    }
    let built_in: Vec<Value> = request
        .server_tools
        .iter()
        .filter_map(|tool| match tool {
            ServerTool::WebSearch => Some(json!({ "googleSearch": {} })),
            ServerTool::WebFetch => Some(json!({ "urlContext": {} })),
            ServerTool::ImageGeneration(_) => None,
        })
        .collect();
    if !built_in.is_empty() {
        tools.extend(built_in);
        body["toolConfig"] = json!({ "includeServerSideToolInvocations": true });
    }
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    body
}

pub fn plain(block: &Block) -> Option<String> {
    let text = match block {
        Block::Text { text, .. } => text.clone(),
        Block::ServerToolResult { sealed } => {
            let part = server_part(sealed)?;
            let call = &part["toolCall"];
            if !call.is_object() {
                return None;
            }
            let tool = call["toolType"].as_str().unwrap_or("tool");
            format!("[{tool} {}]", call["args"])
        }
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Streaming {
    Thought,
    Text,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fold {
    asked: String,
    model: String,
    response: String,
    open: Option<(u64, Streaming)>,
    said: BTreeMap<u64, Block>,
    calls: u64,
    usage: Option<Value>,
    reported_usage: Option<Usage>,
    events: u64,
    ended: bool,
}

impl Fold {
    pub fn new(asked: &str) -> Fold {
        Fold {
            asked: asked.to_owned(),
            model: String::new(),
            response: String::new(),
            open: None,
            said: BTreeMap::new(),
            calls: 0,
            usage: None,
            reported_usage: None,
            events: 0,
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
        let Ok(chunk) = serde_json::from_str::<Value>(data) else {
            let message = format!("event {} is not JSON", self.events);
            return vec![Event::Failed(Failure::new(Class::Wire, message))];
        };
        if chunk["error"].is_object() {
            return vec![Event::Failed(streamed_failure(&chunk["error"]))];
        }
        if let Some(version) = chunk["modelVersion"].as_str() {
            self.model = version.to_owned();
        }
        if let Some(id) = chunk["responseId"].as_str() {
            self.response = id.to_owned();
        }
        if chunk["usageMetadata"].is_object() {
            self.usage = Some(chunk["usageMetadata"].clone());
        }
        let candidate = &chunk["candidates"][0];
        let mut events = Vec::new();
        for part in candidate["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
        {
            events.extend(self.part(part));
            if events.iter().any(Event::ends) {
                return events;
            }
        }
        if let Some(reason) = candidate["finishReason"].as_str() {
            events.extend(self.close());
            events.push(self.finished(reason, candidate));
            return events;
        }
        if let Some(blocked) = chunk["promptFeedback"]["blockReason"].as_str() {
            events.extend(self.close());
            let words = format!("the prompt was blocked: {blocked}");
            events.push(self.reply(Stop::Refusal, Some(words)));
        }
        events
    }

    fn part(&mut self, part: &Value) -> Vec<Event> {
        let signature = part["thoughtSignature"]
            .as_str()
            .filter(|signature| !signature.is_empty())
            .map(str::to_owned);
        let mut events = Vec::new();
        let call = &part["functionCall"];
        if call.is_object() {
            events.extend(self.close());
            if let Some(signature) = signature {
                events.extend(self.whole(sealed_signature(&signature)));
            }
            events.extend(self.call(call));
            return events;
        }
        if let Some(text) = part["text"].as_str() {
            let kind = match part["thought"].as_bool() {
                Some(true) => Streaming::Thought,
                _ => Streaming::Text,
            };
            if !text.is_empty() {
                events.extend(self.stream(kind, text));
            }
            if let Some(signature) = signature {
                events.extend(self.close());
                events.extend(self.whole(sealed_signature(&signature)));
            }
            return events;
        }
        events.extend(self.close());
        let is_server_part = SERVER_PARTS.iter().any(|key| part.get(key).is_some());
        let is_thought = part["thought"].as_bool() == Some(true);
        let inline = &part["inlineData"];
        let image = (!is_thought)
            .then(|| image_block(inline["mimeType"].as_str(), inline["data"].as_str()))
            .flatten();
        if let Some(image) = image {
            match image {
                Ok(block) => events.extend(self.whole(block)),
                Err(failure) => events.push(Event::Failed(failure)),
            }
            return events;
        }
        if is_server_part {
            let sealed = part.to_string();
            events.extend(self.whole(Block::ServerToolResult { sealed }));
        } else if let Some(signature) = signature {
            events.extend(self.whole(sealed_signature(&signature)));
        }
        events
    }

    fn call(&mut self, call: &Value) -> Vec<Event> {
        let given = call["id"].as_str().filter(|id| !id.is_empty());
        let id = match given {
            Some(id) => id.to_owned(),
            None => format!("{MADE_ID}{}-{}", self.response, self.calls),
        };
        self.calls += 1;
        let args = match &call["args"] {
            Value::Null => json!({}),
            args => args.clone(),
        };
        let input = args.to_string();
        let name = call["name"].as_str().unwrap_or_default().to_owned();
        let index = self.said.len() as u64;
        let opened = Block::ToolUse {
            id: id.clone(),
            name: name.clone(),
            input: String::new(),
        };
        self.said.insert(
            index,
            Block::ToolUse {
                id,
                name,
                input: input.clone(),
            },
        );
        vec![
            Event::Block {
                index,
                block: opened,
            },
            Event::Delta { index, text: input },
            Event::End { index },
        ]
    }

    fn stream(&mut self, kind: Streaming, text: &str) -> Vec<Event> {
        let mut events = Vec::new();
        let open = self.open;
        let index = match open {
            Some((index, open)) if open == kind => index,
            _ => {
                events.extend(self.close());
                let index = self.said.len() as u64;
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
                self.said.insert(index, block.clone());
                self.open = Some((index, kind));
                events.push(Event::Block { index, block });
                index
            }
        };
        if let Some(Block::Text { text: held, .. } | Block::Reasoning { text: held, .. }) =
            self.said.get_mut(&index)
        {
            held.push_str(text);
        }
        events.push(Event::Delta {
            index,
            text: text.to_owned(),
        });
        events
    }

    fn close(&mut self) -> Option<Event> {
        let (index, _) = self.open.take()?;
        Some(Event::End { index })
    }

    fn whole(&mut self, block: Block) -> Vec<Event> {
        let index = self.said.len() as u64;
        let opened = match &block {
            Block::Reasoning { text, .. } => Block::Reasoning {
                text: text.clone(),
                sealed: None,
            },
            Block::Image { media, .. } => Block::Image {
                media: media.clone(),
                data: String::new(),
                revised_prompt: String::new(),
            },
            other => other.clone(),
        };
        self.said.insert(index, block);
        vec![
            Event::Block {
                index,
                block: opened,
            },
            Event::End { index },
        ]
    }

    fn finished(&mut self, reason: &str, candidate: &Value) -> Event {
        let calls = self
            .said
            .values()
            .any(|block| matches!(block, Block::ToolUse { .. }));
        let said = match candidate["finishMessage"].as_str() {
            Some(message) => format!("{reason}: {message}"),
            None => reason.to_owned(),
        };
        let refuses = REFUSALS.contains(&reason);
        match (reason, calls, refuses) {
            ("STOP", true, _) => self.reply(Stop::ToolUse, None),
            ("STOP", false, _) => self.reply(Stop::EndTurn, None),
            ("MAX_TOKENS" | "CONTINUATION", _, _) => self.reply(Stop::MaxTokens, None),
            (_, _, true) => self.reply(Stop::Refusal, Some(said)),
            _ => {
                let message = format!("the model's reply ended with {said}");
                Event::Failed(Failure::new(Class::Provider, message))
            }
        }
    }

    fn reply(&mut self, stop: Stop, stop_details: Option<String>) -> Event {
        let said = std::mem::take(&mut self.said).into_values().collect();
        let read = self.usage.as_ref().and_then(usage_of);
        self.reported_usage = read.map(|(usage, _)| usage);
        let (usage, prompt) = match read {
            Some((usage, prompt)) => (usage, Some(prompt)),
            None => (Usage::default(), None),
        };
        let model = match self.model.is_empty() {
            true => self.asked.clone(),
            false => self.model.clone(),
        };
        Event::Reply(Reply {
            model,
            lane: Lane::of(PROVIDER, &self.asked),
            said,
            stop,
            usage,
            prompt,
            context: None,
            stop_details,
        })
    }
}

fn usage_of(meta: &Value) -> Option<(Usage, u64)> {
    let prompt = meta["promptTokenCount"].as_u64()?;
    let count = |key: &str| meta[key].as_u64().unwrap_or_default();
    let cached = count("cachedContentTokenCount");
    let tool_prompt = count("toolUsePromptTokenCount");
    let usage = Usage {
        input: prompt.saturating_sub(cached) + tool_prompt,
        output: count("candidatesTokenCount") + count("thoughtsTokenCount"),
        cache_read: cached,
        cache_write: 0,
    };
    Some((usage, prompt + tool_prompt))
}

fn class_of(status: Option<&str>, message: &str) -> Option<Class> {
    let overflows = message.contains("exceeds the maximum number of tokens");
    match status? {
        "RESOURCE_EXHAUSTED" => Some(Class::Limited),
        "UNAVAILABLE" | "INTERNAL" | "DEADLINE_EXCEEDED" => Some(Class::Overloaded),
        "INVALID_ARGUMENT" if overflows => Some(Class::Overflow),
        "INVALID_ARGUMENT" if crate::blames_a_pdf(message) => Some(Class::Pictures),
        _ => None,
    }
}

pub(crate) fn streamed_failure(error: &Value) -> Failure {
    let status = error["status"].as_str();
    let message = error["message"].as_str().unwrap_or_default();
    let words = format!(
        "the model's reply failed as it streamed, {}: {message}",
        status.unwrap_or("error")
    );
    Failure::new(class_of(status, message).unwrap_or(Class::Provider), words)
}

fn error_of(value: &Value) -> &Value {
    match &value["error"] {
        Value::Null => &value[0]["error"],
        error => error,
    }
}

fn retry_seconds(error: &Value) -> Option<u64> {
    let details = error["details"].as_array()?;
    details.iter().find_map(|detail| {
        let delay = detail["retryDelay"].as_str()?;
        let seconds = delay.strip_suffix('s')?;
        let whole = seconds.split('.').next()?;
        whole.parse::<u64>().ok()
    })
}

fn quota_of(error: &Value) -> Option<String> {
    let details = error["details"].as_array()?;
    details.iter().find_map(|detail| {
        let violations = detail["violations"].as_array()?;
        let named = violations
            .iter()
            .find_map(|broken| broken["quotaId"].as_str());
        named.map(str::to_owned)
    })
}

fn reason_of(error: &Value) -> Option<&str> {
    let details = error["details"].as_array()?;
    details.iter().find_map(|detail| detail["reason"].as_str())
}

pub fn refuses_account(status: u16, body: &[u8]) -> bool {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let key_refused = reason_of(error_of(&value)) == Some("API_KEY_INVALID");
    matches!(status, 401 | 403) || key_refused
}

pub fn refused(status: u16, headers: &[(String, String)], body: &[u8], now: u64) -> Failure {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let error = error_of(&value);
    let code = error["status"].as_str();
    let said = error["message"].as_str();
    let message = match (code, said) {
        (Some(code), Some(said)) => format!("the model answered {status}, {code}: {said}"),
        (None, Some(said)) => format!("the model answered {status}: {said}"),
        (Some(code), None) => format!("the model answered {status}, {code}"),
        _ => match crate::page_words(body) {
            Some(page) if value.is_null() => format!("the model answered {status}: {page}"),
            _ => format!("the model answered {status}"),
        },
    };
    let class = match (class_of(code, said.unwrap_or_default()), status) {
        (Some(class), _) => class,
        (None, 413) => Class::Pictures,
        (None, 429) => Class::Limited,
        (None, 500..) => Class::Overloaded,
        (None, _) => Class::Provider,
    };
    let header_after =
        crate::budget::header(headers, RETRY_AFTER).and_then(|value| value.parse::<u64>().ok());
    let after = retry_seconds(error).or(header_after);
    let reset = match class {
        Class::Limited | Class::Overloaded => after.map(|after| now.saturating_add(after)),
        _ => None,
    };
    let limit = match class {
        Class::Limited => quota_of(error),
        _ => None,
    };
    Failure {
        class,
        message,
        reset,
        limit,
    }
}
