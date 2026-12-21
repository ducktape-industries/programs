//! Google's Interactions API on a Google AI Ultra plan sign-in (`interactions:createPerUserQuota`
//! under the Gemini API's base, the plan's access token as a Bearer token) as the harness wire: a
//! request's body as typed steps, its streamed step events folded into harness events, the plan's models.
use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::google::{self, PROVIDER};
use crate::{
    Block, Class, Event, Failure, Lane, Message, Offered, Reply, Request, ServerTool, Shown, Stop,
    Usage, UserBlock,
};

pub const TURN: &str = "/interactions:createPerUserQuota";
pub const MODELS: [(&str, &str); 6] = [
    ("gemini-helium", "Gemini Helium"),
    ("gemini-4-hydrogen", "Gemini Hydrogen"),
    ("gemini-4-neon", "Gemini Neon"),
    ("gemini-4-carbon", "Gemini Carbon"),
    ("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite"),
    (google::DEFAULT_IMAGE_MODEL, "Gemini Nano Banana 3"),
];
const DONE: &str = "[DONE]";

pub fn offered() -> Vec<Offered> {
    MODELS
        .iter()
        .map(|(id, name)| Offered {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
            priority: None,
            draws: google::draws_model(id),
        })
        .collect()
}

pub fn headers() -> Vec<(String, String)> {
    google::headers()
}

fn text(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn image(media: &str, data: &str) -> Value {
    json!({ "type": "image", "mime_type": media, "data": data })
}

fn user_steps(blocks: &[UserBlock], names: &BTreeMap<String, String>) -> Vec<Value> {
    let mut steps = Vec::new();
    let mut said = Vec::new();
    for block in blocks {
        match block {
            UserBlock::Text { text: written } if !written.is_empty() => said.push(text(written)),
            UserBlock::Text { .. } | UserBlock::SealedImage { .. } => {}
            UserBlock::Image { media, data } => said.push(image(media, data)),
            UserBlock::Result {
                call,
                failed,
                content,
            } => steps.push(result_step(call, *failed, content, names)),
        }
    }
    if !said.is_empty() {
        steps.push(json!({ "type": "user_input", "content": said }));
    }
    steps
}

fn result_step(
    call: &str,
    failed: bool,
    content: &[Shown],
    names: &BTreeMap<String, String>,
) -> Value {
    let mut written = Vec::new();
    let mut images = Vec::new();
    for shown in content {
        match shown {
            Shown::Text { text: said } => written.push(said.as_str()),
            Shown::Image { media, data } => images.push(image(media, data)),
            Shown::SealedImage { .. } => {}
        }
    }
    let written = written.join("\n");
    let result = match images.is_empty() {
        true => json!(written),
        false => {
            let said = (!written.is_empty()).then(|| text(&written));
            Value::Array(said.into_iter().chain(images).collect())
        }
    };
    let name = names.get(call).map_or("tool", String::as_str);
    let mut step = json!({
        "type": "function_result",
        "call_id": call,
        "name": name,
        "result": result,
    });
    if failed {
        step["is_error"] = json!(true);
    }
    step
}

fn model_steps(blocks: &[Block]) -> Vec<Value> {
    let mut steps: Vec<Value> = Vec::new();
    let mut signed = false;
    for block in blocks {
        match block {
            Block::Reasoning {
                text: thought,
                sealed: Some(sealed),
            } => {
                let Some(signature) = google::signature_of(sealed) else {
                    continue;
                };
                signed = true;
                let mut step = json!({ "type": "thought", "signature": signature });
                if !thought.trim().is_empty() {
                    step["summary"] = json!([text(thought)]);
                }
                steps.push(step);
            }
            Block::Text { text: said, .. } | Block::Summary { text: said, .. }
                if !said.is_empty() =>
            {
                let follows_output = steps
                    .last()
                    .is_some_and(|step| step["type"] == "model_output");
                match (follows_output, steps.last_mut()) {
                    (true, Some(step)) => {
                        if let Some(content) = step["content"].as_array_mut() {
                            content.push(text(said));
                        }
                    }
                    _ => steps.push(json!({ "type": "model_output", "content": [text(said)] })),
                }
            }
            Block::ToolUse { id, name, input } => {
                if !signed {
                    steps.push(json!({ "type": "thought", "signature": google::SKIP_SIGNATURE }));
                    signed = true;
                }
                let arguments: Value = serde_json::from_str(input)
                    .ok()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({}));
                steps.push(json!({
                    "type": "function_call",
                    "id": id,
                    "name": name,
                    "arguments": arguments,
                }));
            }
            _ => {}
        }
    }
    steps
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

pub fn body(request: &Request) -> Value {
    let request = &crate::fit::fit(request, PROVIDER);
    let names = call_names(request);
    let mut input = Vec::new();
    for message in &request.messages {
        match message {
            Message::User { blocks } => input.extend(user_steps(blocks, &names)),
            Message::Assistant { blocks, .. } => input.extend(model_steps(blocks)),
        }
    }
    let image_asked = request.server_tools.iter().find_map(|tool| match tool {
        ServerTool::ImageGeneration(asked) => Some(asked.as_ref()),
        _ => None,
    });
    if let Some(mask) = image_asked.and_then(|asked| asked.input_image_mask.as_ref()) {
        let mut part = image(&mask.media, &mask.data);
        part["annotations"] = json!([{ "type": "image_metadata", "reference_type": "mask" }]);
        let user_content = input
            .last_mut()
            .filter(|step| step["type"] == "user_input")
            .and_then(|step| step["content"].as_array_mut());
        match user_content {
            Some(content) => {
                if let Some(base) = content.iter_mut().find(|item| item["type"] == "image") {
                    base["annotations"] =
                        json!([{ "type": "image_metadata", "reference_type": "base_image" }]);
                }
                content.push(part);
            }
            None => input.push(json!({ "type": "user_input", "content": [part] })),
        }
    }
    let mut config = json!({
        "thinking_summaries": "auto",
    });
    if request.max_tokens > 0 {
        config["max_output_tokens"] = json!(request.max_tokens);
    }
    if let Some(asked) = request.thinking {
        config["thinking_level"] = json!(google::level(asked));
    }
    let mut body = json!({
        "model": google::bare(&request.model),
        "store": false,
        "stream": true,
        "generation_config": config,
        "input": input,
    });
    if let Some(asked) = image_asked {
        let mut format = json!({ "type": "image" });
        if let Some(mime) = google::image_mime(asked.output_format.as_deref()) {
            format["mime_type"] = json!(mime);
        }
        if let Some(background) = &asked.background {
            format["background"] = json!(background);
        }
        if let Some(ratio) =
            google::image_aspect_ratio(asked.aspect_ratio.as_deref(), asked.size.as_deref())
        {
            format["aspect_ratio"] = json!(ratio);
        }
        if let Some(size) = google::image_size(asked.size.as_deref()) {
            format["image_size"] = json!(size);
        }
        body["response_format"] = format;
    }
    let system: Vec<&str> = request
        .system
        .iter()
        .map(String::as_str)
        .filter(|said| !said.is_empty())
        .collect();
    if !system.is_empty() {
        body["system_instruction"] = json!(system.join("\n\n"));
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.schema,
                })
            })
            .collect();
        body["tools"] = json!(tools);
    }
    body
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fold {
    asked: String,
    model: String,
    open: BTreeMap<u64, u64>,
    signatures: BTreeMap<u64, String>,
    said: BTreeMap<u64, Block>,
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
            open: BTreeMap::new(),
            signatures: BTreeMap::new(),
            said: BTreeMap::new(),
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
        let closing_marker = data.trim() == DONE;
        let nothing_to_read = self.ended || closing_marker;
        if nothing_to_read {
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
        let index = event["index"].as_u64().unwrap_or_default();
        match event["event_type"].as_str().unwrap_or_default() {
            "step.start" => self.start(index, &event["step"]),
            "step.delta" => self.delta(index, &event["delta"]),
            "step.stop" => self.stop(index).into_iter().collect(),
            "interaction.completed" => self.completed(&event["interaction"]),
            "error" => vec![Event::Failed(google::streamed_failure(&event["error"]))],
            _ => Vec::new(),
        }
    }

    fn opened(&mut self, wire: u64, block: Block) -> Vec<Event> {
        let index = self.said.len() as u64;
        let shown = match &block {
            Block::Reasoning { .. } => Block::Reasoning {
                text: String::new(),
                sealed: None,
            },
            other => other.clone(),
        };
        self.said.insert(index, block);
        self.open.insert(wire, index);
        vec![Event::Block {
            index,
            block: shown,
        }]
    }

    fn start(&mut self, wire: u64, step: &Value) -> Vec<Event> {
        let mut events = Vec::new();
        match step["type"].as_str().unwrap_or_default() {
            "thought" => {
                let block = Block::Reasoning {
                    text: String::new(),
                    sealed: None,
                };
                events.extend(self.opened(wire, block));
                if let Some(signature) = step["signature"].as_str() {
                    self.signed(wire, signature);
                }
                for summary in step["summary"].as_array().into_iter().flatten() {
                    events.extend(self.grown(wire, summary["text"].as_str()));
                }
            }
            "model_output" => {
                let block = Block::Text {
                    text: String::new(),
                    citations: Vec::new(),
                };
                events.extend(self.opened(wire, block));
                for content in step["content"].as_array().into_iter().flatten() {
                    if content["type"] == "image" {
                        events.extend(
                            self.push_image(
                                content["mime_type"].as_str(),
                                content["data"].as_str(),
                            ),
                        );
                        if events.iter().any(Event::ends) {
                            return events;
                        }
                    } else {
                        events.extend(self.grown(wire, content["text"].as_str()));
                    }
                }
            }
            "function_call" => {
                let block = Block::ToolUse {
                    id: step["id"].as_str().unwrap_or_default().to_owned(),
                    name: step["name"].as_str().unwrap_or_default().to_owned(),
                    input: String::new(),
                };
                events.extend(self.opened(wire, block));
                let given = step["arguments"]
                    .as_object()
                    .filter(|arguments| !arguments.is_empty())
                    .map(|arguments| Value::Object(arguments.clone()).to_string());
                events.extend(self.grown(wire, given.as_deref()));
            }
            _ => {}
        }
        events
    }

    fn signed(&mut self, wire: u64, signature: &str) {
        let Some(index) = self.open.get(&wire) else {
            return;
        };
        self.signatures
            .entry(*index)
            .or_default()
            .push_str(signature);
    }

    fn grown(&mut self, wire: u64, grown: Option<&str>) -> Option<Event> {
        let grown = grown.filter(|grown| !grown.is_empty())?;
        let index = *self.open.get(&wire)?;
        match self.said.get_mut(&index)? {
            Block::Text { text: held, .. }
            | Block::Reasoning { text: held, .. }
            | Block::ToolUse { input: held, .. } => held.push_str(grown),
            _ => return None,
        }
        Some(Event::Delta {
            index,
            text: grown.to_owned(),
        })
    }

    fn push_image(&mut self, media: Option<&str>, data: Option<&str>) -> Vec<Event> {
        let Some(image) = google::image_block(media, data) else {
            return Vec::new();
        };
        let block = match image {
            Ok(block) => block,
            Err(failure) => return vec![Event::Failed(failure)],
        };
        let media = match &block {
            Block::Image { media, .. } => media.clone(),
            _ => String::new(),
        };
        let index = self.said.len() as u64;
        let opened = Block::Image {
            media,
            data: String::new(),
            revised_prompt: String::new(),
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

    fn delta(&mut self, wire: u64, delta: &Value) -> Vec<Event> {
        if delta["type"] == "image" {
            return self.push_image(delta["mime_type"].as_str(), delta["data"].as_str());
        }
        let grown = match delta["type"].as_str().unwrap_or_default() {
            "text" => delta["text"].as_str(),
            "thought_summary" => delta["content"]["text"].as_str(),
            "arguments_delta" => delta["arguments"].as_str(),
            "thought_signature" => {
                if let Some(signature) = delta["signature"].as_str() {
                    self.signed(wire, signature);
                }
                None
            }
            _ => None,
        };
        self.grown(wire, grown).into_iter().collect()
    }

    fn stop(&mut self, wire: u64) -> Option<Event> {
        let index = self.open.remove(&wire)?;
        let signature = self.signatures.remove(&index);
        match self.said.get_mut(&index) {
            Some(Block::Reasoning { sealed, .. }) => {
                *sealed =
                    signature.map(|signature| json!({ "thoughtSignature": signature }).to_string());
            }
            Some(Block::ToolUse { input, .. }) if input.is_empty() => {
                *input = "{}".to_owned();
            }
            _ => {}
        }
        Some(Event::End { index })
    }

    fn completed(&mut self, interaction: &Value) -> Vec<Event> {
        let open: Vec<u64> = self.open.keys().copied().collect();
        let mut events: Vec<Event> = open
            .into_iter()
            .filter_map(|wire| self.stop(wire))
            .collect();
        if interaction["usage"].is_object() {
            self.usage = Some(interaction["usage"].clone());
        }
        if let Some(model) = interaction["model"].as_str() {
            self.model = model.to_owned();
        }
        let has_image = self
            .said
            .values()
            .any(|block| matches!(block, Block::Image { .. }));
        if !has_image {
            for step in interaction["steps"].as_array().into_iter().flatten() {
                if step["type"] == "model_output" {
                    for content in step["content"].as_array().into_iter().flatten() {
                        if content["type"] == "image" {
                            events.extend(self.push_image(
                                content["mime_type"].as_str(),
                                content["data"].as_str(),
                            ));
                            if events.iter().any(Event::ends) {
                                return events;
                            }
                        }
                    }
                }
            }
            for output in interaction["outputs"].as_array().into_iter().flatten() {
                if output["type"] == "image" {
                    events.extend(
                        self.push_image(output["mime_type"].as_str(), output["data"].as_str()),
                    );
                    if events.iter().any(Event::ends) {
                        return events;
                    }
                }
            }
        }
        let calls = self
            .said
            .values()
            .any(|block| matches!(block, Block::ToolUse { .. }));
        let status = interaction["status"].as_str().unwrap_or_default();
        let ended = match (status, calls) {
            ("completed", true) | ("requires_action", _) => self.reply(Stop::ToolUse),
            ("completed", false) => self.reply(Stop::EndTurn),
            ("incomplete", _) => self.reply(Stop::MaxTokens),
            _ => {
                let said = interaction["error"]["message"].as_str().unwrap_or(status);
                let message = format!("the interaction ended {status}: {said}");
                Event::Failed(Failure::new(Class::Provider, message))
            }
        };
        events.push(ended);
        events
    }

    fn reply(&mut self, stop: Stop) -> Event {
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
            stop_details: None,
        })
    }
}

fn usage_of(usage: &Value) -> Option<(Usage, u64)> {
    let prompt = usage["total_input_tokens"].as_u64()?;
    let count = |key: &str| usage[key].as_u64().unwrap_or_default();
    let cached = count("total_cached_tokens");
    let read = Usage {
        input: prompt.saturating_sub(cached),
        output: count("total_output_tokens") + count("total_thought_tokens"),
        cache_read: cached,
        cache_write: 0,
    };
    Some((read, prompt))
}
