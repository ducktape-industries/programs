//! Anthropic's Messages API as the harness wire: a request's body, its server-sent events folded
//! into harness events, an answer that is no reply read as a failure, a thread's summary, and a
//! model's window.
use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use model_adapter_trait::events;
use model_adapter_trait::summary::Metered;
use model_adapter_trait::usage::{share, windows_in};
use model_adapter_trait::{Naming, Window, header, naming, tools};
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Model, Offered, PDF, Pictures, Reply, Request,
    ServerTool, Shown, Stop, Summarized, SummaryEvent, Thinking, Tool, Usage, UserBlock,
    blames_a_pdf, page_words,
};

pub const PROVIDER: &str = "anthropic";
pub const MESSAGES: &str = "/v1/messages";
pub const VERSION: &str = "2023-06-01";
pub const LISTED: &str = "/v1/models?limit=1000";
pub const USAGE: &str = "/api/oauth/usage";
pub const PROFILE: &str = "/api/oauth/profile";
pub const AGENT_IDENTITY: &str = "You are a Claude agent, built on Anthropic's Claude Agent SDK.";
pub const COMPACTION_BETA: &str = "compact-2026-09-04";
pub const TOOL_CHANGES_BETA: &str = "inline-tools-2026-09-15";
const WITHOUT_TOOLS: &str = "Do not call tools; respond with the summary text only.";
const WEB_SEARCH: &str = "web_search_20250305";
const WEB_FETCH: &str = "web_fetch_20250910";
const OVERFLOWED: &str = "model_context_window_exceeded";
const CLAIM: &str = "anthropic-ratelimit-unified-representative-claim";
const RETRY_AFTER: &str = "retry-after";
const UNIFIED: &str = "anthropic-ratelimit-unified-";
const OVERAGE_INCLUDED: &str = "seven_day_overage_included";
const OF_FABLE: &str = "seven_day_fable";
const IMAGE_BASE64: u64 = 5 * 1024 * 1024;
const IMAGE_SIDE: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Turn,
    Summary,
}

pub fn model_path(name: &str) -> String {
    format!("/v1/models/{name}")
}

pub fn headers(request: &Request, ask: Ask) -> Vec<(String, String)> {
    let compacts = ask == Ask::Summary || carries_a_compaction(request);
    let mut headers = model_headers();
    headers.push(("content-type".to_owned(), "application/json".to_owned()));
    let compaction = compacts.then_some(COMPACTION_BETA);
    let tool_changes = tells_tool_changes(request).then_some(TOOL_CHANGES_BETA);
    let betas: Vec<&str> = compaction.into_iter().chain(tool_changes).collect();
    if !betas.is_empty() {
        headers.push(("anthropic-beta".to_owned(), betas.join(",")));
    }
    headers
}

pub fn model_headers() -> Vec<(String, String)> {
    vec![("anthropic-version".to_owned(), VERSION.to_owned())]
}

pub fn offered(body: &[u8]) -> Option<Vec<Offered>> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let rows = value.get("data")?.as_array()?;
    let offered = rows.iter().filter_map(|row| {
        let id = row.get("id")?.as_str()?.to_owned();
        let name = row.get("display_name").and_then(Value::as_str);
        let name = name.unwrap_or(&id).to_owned();
        Some(Offered {
            id,
            name,
            priority: None,
            draws: false,
        })
    });
    Some(offered.collect())
}

fn carries_a_compaction(request: &Request) -> bool {
    let sealed = |block: &Block| {
        matches!(
            block,
            Block::Summary {
                sealed: Some(_),
                ..
            }
        )
    };
    request.messages.iter().any(|message| match message {
        Message::Assistant { blocks, .. } => blocks.iter().any(sealed),
        Message::User { .. } => false,
    })
}

fn release(model: &str) -> Option<(String, Vec<u64>)> {
    let families = ["Opus", "Fable", "Mythos", "Sonnet", "Haiku"];
    let named = Naming {
        prefix: "claude".to_owned(),
        families: families.map(str::to_owned).to_vec(),
        family_last: false,
        dated: true,
    };
    let (family, version) = naming::release(&named, model)?;
    Some((family.to_owned(), version))
}

pub fn takes_tool_changes(model: &str) -> bool {
    let Some((family, version)) = release(model) else {
        return false;
    };
    let first: &[u64] = match family.as_str() {
        "Fable" | "Mythos" => &[5],
        "Opus" => &[4, 8],
        _ => &[5, 5],
    };
    version.as_slice() >= first
}

pub fn thinks_unasked(model: &str) -> bool {
    release(model).is_some_and(|(_, version)| version[0] >= 5)
}

fn tells_tool_changes(request: &Request) -> bool {
    request.messages.iter().any(|message| match message {
        Message::User { blocks } => blocks
            .iter()
            .any(|block| matches!(block, UserBlock::Tools { .. })),
        Message::Assistant { .. } => false,
    })
}

/// The request as its model takes changes to its tools: told of each where it was made, or only of the
/// tools as they stand.
pub fn told_of_tools(request: Request) -> Request {
    match takes_tool_changes(&request.model) {
        true => request,
        false => tools::as_they_stand(request),
    }
}

fn cached() -> Value {
    json!({ "type": "ephemeral", "ttl": "1h" })
}

fn mark(block: Option<&mut Value>) {
    if let Some(Value::Object(block)) = block {
        block.insert("cache_control".into(), cached());
    }
}

fn server_definition(tool: &ServerTool) -> Option<Value> {
    let kind = match tool {
        ServerTool::WebSearch => WEB_SEARCH,
        ServerTool::WebFetch => WEB_FETCH,
        ServerTool::ImageGeneration(_) => return None,
    };
    Some(json!({ "type": kind, "name": tool.word() }))
}

fn thought(body: &mut Map<String, Value>, request: &Request) {
    let effort = match request.thinking {
        None | Some(Thinking::Off) => None,
        Some(Thinking::Low) => Some("low"),
        Some(Thinking::Medium) => Some("medium"),
        Some(Thinking::High) => Some("high"),
        Some(Thinking::Xhigh) => Some("xhigh"),
        Some(Thinking::Max) => Some("max"),
    };
    let will_think = effort.is_some() || thinks_unasked(&request.model);
    if !will_think {
        return;
    }
    let thinking = json!({ "type": "adaptive", "display": "summarized" });
    body.insert("thinking".into(), thinking);
    if let Some(effort) = effort {
        body.insert("output_config".into(), json!({ "effort": effort }));
    }
}

fn definition(tool: &Tool) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "input_schema": tool.schema,
        "eager_input_streaming": true,
    })
}

fn tool_changes(message: &Message) -> Option<Value> {
    let Message::User { blocks } = message else {
        return None;
    };
    let mut content = Vec::new();
    for block in blocks {
        let UserBlock::Tools { defined, withdrawn } = block else {
            continue;
        };
        content.extend(withdrawn.iter().map(|name| {
            let tool = json!({ "type": "tool_reference", "name": name });
            json!({ "type": "tool_removal", "tool": tool })
        }));
        content.extend(defined.iter().map(|tool| {
            let tool = json!({ "type": "tool_definition", "definition": definition(tool) });
            json!({ "type": "tool_addition", "tool": tool })
        }));
    }
    (!content.is_empty()).then(|| json!({ "role": "system", "content": content }))
}

/// The body of a request `told_of_tools`.
pub fn body(request: &Request, ask: Ask) -> Value {
    let mut tools: Vec<Value> = request.tools.iter().map(definition).collect();
    tools.extend(request.server_tools.iter().filter_map(server_definition));
    mark(tools.last_mut());
    let mut body = Map::new();
    body.insert("model".into(), json!(request.model));
    body.insert("max_tokens".into(), json!(request.max_tokens));
    thought(&mut body, request);
    body.insert("tools".into(), Value::Array(tools));
    let mut system: Vec<Value> = request
        .system
        .iter()
        .filter_map(|text| text_block(text))
        .collect();
    let mut end = system.iter_mut().rev();
    mark(end.next());
    mark(end.next());
    if !system.is_empty() {
        body.insert("system".into(), Value::Array(system));
    }
    let follows_a_deferral: Vec<bool> = std::iter::once(false)
        .chain(request.messages.iter().map(defers_a_server_tool))
        .collect();
    let mut messages: Vec<Value> = request
        .messages
        .iter()
        .zip(&follows_a_deferral)
        .map(|(message, follows)| message_json(message, *follows))
        .collect();
    let last = messages.last_mut();
    mark(last.and_then(|message| message["content"].as_array_mut()?.last_mut()));
    let changes = request.messages.iter().map(tool_changes);
    let messages: Vec<Value> = messages
        .into_iter()
        .zip(changes)
        .flat_map(|(message, changes)| std::iter::once(message).chain(changes))
        .collect();
    body.insert("messages".into(), Value::Array(messages));
    body.insert("stream".into(), json!(true));
    if ask == Ask::Summary {
        let mut compaction = json!({"type":"summarize"});
        if let Some(instruction) = &request.compaction_instruction {
            compaction["instructions"] = json!(format!("{instruction}\n\n{WITHOUT_TOOLS}"));
        }
        body.insert("compaction".into(), compaction);
    }
    Value::Object(body)
}

fn unmarked_for_an_hour(blocks: Option<&mut Value>) {
    let blocks = blocks.and_then(Value::as_array_mut);
    for block in blocks.into_iter().flatten() {
        if let Some(Value::Object(mark)) = block.get_mut("cache_control") {
            mark.remove("ttl");
        }
    }
}

/// The body as a server that is not Anthropic's own takes it: without what only that one is sure to know,
/// and with how to think told to Claude alone, since a model of another maker decides that itself.
pub fn elsewhere(mut body: Value) -> Value {
    let claude = body["model"]
        .as_str()
        .is_some_and(|model| model.contains("claude"));
    let Value::Object(fields) = &mut body else {
        return body;
    };
    if !claude {
        fields.remove("thinking");
        fields.remove("output_config");
    }
    let tools = fields.get("tools").and_then(Value::as_array);
    if tools.is_some_and(Vec::is_empty) {
        fields.remove("tools");
    }
    let tools = fields.get_mut("tools").and_then(Value::as_array_mut);
    for tool in tools.into_iter().flatten().filter_map(Value::as_object_mut) {
        tool.remove("eager_input_streaming");
    }
    unmarked_for_an_hour(fields.get_mut("tools"));
    unmarked_for_an_hour(fields.get_mut("system"));
    let messages = fields.get_mut("messages").and_then(Value::as_array_mut);
    let last = messages.and_then(|messages| messages.last_mut());
    unmarked_for_an_hour(last.and_then(|last| last.get_mut("content")));
    body
}

/// The body as the account's own kind of access has it: a login's opens with the words that name the
/// program it was given to, a key's without them.
pub fn signed(mut body: Value, signed_in: bool) -> Value {
    let Some(fields) = body.as_object_mut() else {
        return body;
    };
    let system = fields
        .entry("system")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(blocks) = system.as_array_mut() else {
        return body;
    };
    let alone = unsigned(blocks);
    if signed_in {
        let identity = json!({ "type": "text", "text": AGENT_IDENTITY });
        blocks.insert(0, alone.unwrap_or(identity));
    }
    let emptied = blocks.is_empty();
    if emptied {
        fields.remove("system");
    }
    body
}

fn unsigned(blocks: &mut Vec<Value>) -> Option<Value> {
    let rest = blocks
        .first()
        .and_then(|block| block.get("text"))
        .and_then(Value::as_str)
        .and_then(|text| text.strip_prefix(AGENT_IDENTITY))
        .map(|rest| rest.trim_start().to_owned())?;
    if !rest.is_empty() {
        blocks[0]["text"] = json!(rest);
        return None;
    }
    let mut alone = blocks.remove(0);
    alone["text"] = json!(AGENT_IDENTITY);
    Some(alone)
}

fn message_json(message: &Message, follows_a_deferral: bool) -> Value {
    let (role, content) = match message {
        Message::User { blocks } => ("user", user_content(blocks, follows_a_deferral)),
        Message::Assistant { blocks, .. } => {
            let content: Vec<Value> = blocks.iter().filter_map(block_json).collect();
            ("assistant", content)
        }
    };
    json!({ "role": role, "content": message_content(content) })
}

fn message_content(mut blocks: Vec<Value>) -> Vec<Value> {
    let is_thinking =
        |block: &Value| block["type"] == "thinking" || block["type"] == "redacted_thinking";
    let last_said = blocks.iter().rposition(|block| !is_thinking(block));
    blocks.truncate(last_said.map_or(0, |last| last + 1));
    if blocks.is_empty() {
        blocks.push(json!({ "type": "text", "text": "(nothing)" }));
    }
    blocks
}

const IMAGE_LEFT_OUT: &str = "(an image left out: a failed tool result holds only text)";

fn defers_a_server_tool(message: &Message) -> bool {
    let Message::Assistant { blocks, .. } = message else {
        return false;
    };
    let answered: BTreeSet<String> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::ServerToolResult { sealed } => answers(sealed),
            _ => None,
        })
        .collect();
    blocks.iter().any(|block| match block {
        Block::ServerToolUse { id, .. } => !answered.contains(id),
        _ => false,
    })
}

fn into_last_result(blocks: &mut Vec<Value>, block: Value) {
    let last_result = blocks
        .iter()
        .rposition(|spelled| spelled["type"] == "tool_result");
    let Some(index) = last_result else {
        blocks.push(block);
        return;
    };
    let result = &mut blocks[index];
    let failed = result["is_error"] == true;
    let mut content = match result["content"].take() {
        Value::Array(content) => content,
        Value::String(text) => text_block(&text).into_iter().collect(),
        _ => Vec::new(),
    };
    content.push(kept_in(failed, block));
    result["content"] = Value::Array(content);
}

fn kept_in(failed: bool, block: Value) -> Value {
    let a_failed_result_refuses_it = failed && block["type"] != "text";
    if a_failed_result_refuses_it {
        return json!({ "type": "text", "text": IMAGE_LEFT_OUT });
    }
    block
}

fn image(media: &str, data: &str) -> Value {
    let kind = match media {
        PDF => "document",
        _ => "image",
    };
    json!({ "type": kind, "source": { "type": "base64", "media_type": media, "data": data } })
}

fn shown(shown: &Shown) -> Option<Value> {
    match shown {
        Shown::Text { text } => text_block(text),
        Shown::Image { media, data } => Some(image(media, data)),
        Shown::Kept { .. } => None,
    }
}

fn user_content(blocks: &[UserBlock], follows_a_deferral: bool) -> Vec<Value> {
    let (mut content, beside): (Vec<Value>, Vec<Value>) = blocks
        .iter()
        .flat_map(|block| user_block(block, follows_a_deferral))
        .partition(|block| block["type"] == "tool_result");
    if !follows_a_deferral {
        content.extend(beside);
        return content;
    }
    for block in beside {
        into_last_result(&mut content, block);
    }
    content
}

fn tool_result(call: &str, failed: bool, content: Value) -> Value {
    json!({
        "type": "tool_result",
        "tool_use_id": tool_id(call),
        "is_error": failed,
        "content": content,
    })
}

fn user_block(block: &UserBlock, follows_a_deferral: bool) -> Vec<Value> {
    match block {
        UserBlock::Text { text } => text_block(text).into_iter().collect(),
        UserBlock::Image { media, data } => vec![image(media, data)],
        UserBlock::Kept { .. } | UserBlock::Tools { .. } => Vec::new(),
        UserBlock::Result {
            call,
            failed: true,
            content,
        } if content
            .iter()
            .any(|shown| matches!(shown, Shown::Image { .. })) =>
        {
            if follows_a_deferral {
                let kept = content
                    .iter()
                    .filter_map(shown)
                    .map(|block| kept_in(true, block));
                return vec![tool_result(call, true, Value::Array(kept.collect()))];
            }
            let (words, beside) = match &content[..] {
                [Shown::Text { text }, beside @ ..] => (text.as_str(), beside),
                beside => ("", beside),
            };
            let mut blocks = vec![tool_result(call, true, json!(words))];
            blocks.extend(beside.iter().filter_map(shown));
            blocks
        }
        UserBlock::Result {
            call,
            failed,
            content,
        } => {
            let content = match &content[..] {
                [Shown::Text { text }] => json!(text),
                _ => Value::Array(content.iter().filter_map(shown).collect()),
            };
            vec![tool_result(call, *failed, content)]
        }
    }
}

fn input_of(input: &str) -> Value {
    serde_json::from_str(input).unwrap_or_else(|_| json!({}))
}

fn text_block(text: &str) -> Option<Value> {
    let is_blank = text.trim().is_empty();
    (!is_blank).then(|| json!({ "type": "text", "text": text }))
}

fn block_json(block: &Block) -> Option<Value> {
    match block {
        Block::Text { text, citations } => {
            let mut block = text_block(text)?;
            if !citations.is_empty() {
                let citations: Vec<Value> = citations
                    .iter()
                    .filter_map(|citation| serde_json::from_str(citation).ok())
                    .collect();
                block["citations"] = json!(citations);
            }
            Some(block)
        }
        Block::Reasoning {
            text,
            sealed: Some(signature),
        } => Some(json!({
            "type": "thinking",
            "thinking": text,
            "signature": signature,
        })),
        Block::Reasoning { sealed: None, .. } => None,
        Block::Redacted { sealed } => Some(json!({ "type": "redacted_thinking", "data": sealed })),
        Block::ToolUse { id, name, input } => Some(json!({
            "type": "tool_use",
            "id": tool_id(id),
            "name": name,
            "input": input_of(input),
        })),
        Block::ServerToolUse { id, name, input } => Some(json!({
            "type": "server_tool_use",
            "id": id,
            "name": name,
            "input": input_of(input),
        })),
        Block::ServerToolResult { sealed } => serde_json::from_str(sealed).ok(),
        Block::Summary {
            sealed: Some(sealed),
            ..
        } => serde_json::from_str(sealed).ok(),
        Block::Summary { text, .. } => text_block(text),
        Block::Image { .. } | Block::Kept { .. } | Block::Undrawn { .. } | Block::Unknown => None,
    }
}

pub fn tool_id(id: &str) -> String {
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    if !id.is_empty() && id.bytes().all(fits) {
        return id.to_owned();
    }
    id.bytes()
        .map(|byte| match byte {
            b'_' => "__".to_owned(),
            byte if fits(byte) => char::from(byte).to_string(),
            byte => format!("_{byte:02x}"),
        })
        .collect()
}

pub fn plain(block: &Block) -> Option<String> {
    let text = match block {
        Block::ServerToolUse { name, input, .. } => {
            let input: Value = serde_json::from_str(input).ok()?;
            match name.as_str() {
                "web_search" => format!("Web search for: {}", input["query"].as_str()?),
                "web_fetch" => format!("Page requested: {}", input["url"].as_str()?),
                _ => format!("Earlier use of {name}: {}", tools::details(&input)),
            }
        }
        Block::ServerToolResult { sealed } => plain_result(sealed),
        Block::Text { text, citations } => plain_cited(text, citations),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn plain_cited(text: &str, citations: &[String]) -> String {
    let mut lines = vec![text.to_owned()];
    for citation in citations {
        let Ok(value) = serde_json::from_str::<Value>(citation) else {
            continue;
        };
        let (title, url) = (text_of(&value, "title"), text_of(&value, "url"));
        let source = format!("{title} {url}").trim().to_owned();
        if !url.is_empty() && !lines.contains(&source) {
            lines.push(source);
        }
    }
    lines.join("\n")
}

fn plain_result(block: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(block) else {
        return String::new();
    };
    let kind = text_of(&value, "type");
    let content = &value["content"];
    if let Some(code) = content["error_code"].as_str() {
        return format!("The request failed: {code}");
    }
    let label = match kind.as_str() {
        "web_search_tool_result" => "Search results:".to_owned(),
        "web_fetch_tool_result" => "Page returned:".to_owned(),
        _ => format!("Tool result ({kind}):"),
    };
    let mut lines = vec![label];
    let page = |item: &Value| {
        let (title, url) = (text_of(item, "title"), text_of(item, "url"));
        (!url.is_empty()).then(|| format!("{title} {url}").trim().to_owned())
    };
    match content {
        Value::Array(items) if items.is_empty() => lines.push("No results.".to_owned()),
        Value::Array(items) => lines.extend(items.iter().filter_map(page)),
        Value::Object(_) => {
            lines.extend(page(content));
            let source = &content["content"]["source"];
            lines.extend(
                source["data"]
                    .as_str()
                    .filter(|_| source["type"] == "text")
                    .map(str::to_owned),
            );
        }
        _ => {}
    }
    lines.join("\n")
}

pub fn answers(sealed: &str) -> Option<String> {
    let value: Value = serde_json::from_str(sealed).ok()?;
    value["tool_use_id"].as_str().map(str::to_owned)
}

/// The limits an answer's headers tell of.
pub fn limits(headers: &[(String, String)]) -> Vec<Window> {
    let mut windows: Vec<Window> = Vec::new();
    for (key, value) in headers {
        let key = key.to_ascii_lowercase();
        let named = key.strip_prefix(UNIFIED);
        let named = named.and_then(|rest| rest.strip_suffix("-utilization"));
        let Some(name) = named.filter(|name| !name.is_empty()) else {
            continue;
        };
        let reset = header(headers, &format!("{UNIFIED}{name}-reset"));
        let reset: u64 = reset.and_then(|raw| raw.parse().ok()).unwrap_or_default();
        let (Some(used), Some(reset)) = (share(value), reset.checked_mul(1000)) else {
            continue;
        };
        let name = period_of(name);
        if !windows.iter().any(|window| window.name == name) {
            windows.push(Window { name, used, reset });
        }
    }
    windows
}

fn period_of(name: &str) -> String {
    let (length, part) = match name.split_once('_') {
        Some((length, part)) => (length, Some(part)),
        None => (name, None),
    };
    let length = match length {
        "5h" => "five_hour",
        "7d" => "seven_day",
        _ => return format!("unified/{name}"),
    };
    match part {
        None => length.to_owned(),
        Some(_) if name == "7d_oi" => OF_FABLE.to_owned(),
        Some(part) => format!("{length}_{part}"),
    }
}

pub fn used(answered: &Value) -> Vec<Window> {
    let rows = answered["limits"].as_array().into_iter().flatten();
    let rows: Map<String, Value> = rows
        .filter_map(|row| {
            let told = json!({ "utilization": row["percent"], "resets_at": row["resets_at"] });
            Some((row_name(row)?, told))
        })
        .collect();
    let mut windows = windows_in(answered, "");
    for window in windows_in(&Value::Object(rows), "") {
        if !windows.iter().any(|held| held.name == window.name) {
            windows.push(window);
        }
    }
    windows
}

fn row_name(row: &Value) -> Option<String> {
    let kind = row["kind"].as_str()?;
    let mut scopes = row["scope"].as_object().into_iter().flat_map(Map::values);
    let part = scopes.find_map(|scope| scope["display_name"].as_str());
    let part = part.map(|part| {
        let part = part.to_lowercase();
        part.replace(|c: char| !c.is_alphanumeric(), "_")
    });
    Some(match (kind, part) {
        ("session", None) => "five_hour".to_owned(),
        ("weekly_all", None) => "seven_day".to_owned(),
        ("weekly_scoped", Some(part)) => format!("seven_day_{part}"),
        (kind, None) => kind.to_owned(),
        (kind, Some(part)) => format!("{kind}_{part}"),
    })
}

fn rejected(headers: &[(String, String)]) -> Option<(String, Option<u64>)> {
    let mut hit: Option<(String, Option<u64>)> = None;
    for (key, value) in headers {
        let key = key.to_ascii_lowercase();
        let named = key.strip_prefix(UNIFIED);
        let Some(name) = named.and_then(|rest| rest.strip_suffix("-status")) else {
            continue;
        };
        let window = header(headers, &format!("{UNIFIED}{name}-utilization")).is_some();
        if name.is_empty() || !window || !value.trim().eq_ignore_ascii_case("rejected") {
            continue;
        }
        let reset =
            header(headers, &format!("{UNIFIED}{name}-reset")).and_then(|raw| raw.parse().ok());
        if hit.as_ref().is_none_or(|(_, held)| reset > *held) {
            hit = Some((period_of(name), reset));
        }
    }
    hit
}

fn limit_hit(headers: &[(String, String)]) -> (Option<String>, Option<u64>) {
    if let Some((name, reset)) = rejected(headers) {
        return (Some(name), reset);
    }
    let claim = header(headers, CLAIM).map(|claim| match claim {
        OVERAGE_INCLUDED => OF_FABLE.to_owned(),
        claim => claim.to_owned(),
    });
    let reset = header(headers, &format!("{UNIFIED}reset")).and_then(|raw| raw.parse().ok());
    (claim, reset)
}

fn text_of(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn read_block(block: &Value) -> Option<Block> {
    match block["type"].as_str()? {
        "text" => Some(Block::Text {
            text: text_of(block, "text"),
            citations: block["citations"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Value::to_string)
                .collect(),
        }),
        "thinking" => {
            let signature = text_of(block, "signature");
            Some(Block::Reasoning {
                text: text_of(block, "thinking"),
                sealed: (!signature.is_empty()).then_some(signature),
            })
        }
        "redacted_thinking" => Some(Block::Redacted {
            sealed: text_of(block, "data"),
        }),
        "tool_use" => Some(Block::ToolUse {
            id: text_of(block, "id"),
            name: text_of(block, "name"),
            input: block["input"].to_string(),
        }),
        "server_tool_use" => Some(Block::ServerToolUse {
            id: text_of(block, "id"),
            name: text_of(block, "name"),
            input: block["input"].to_string(),
        }),
        result if result.ends_with("_tool_result") => Some(Block::ServerToolResult {
            sealed: block.to_string(),
        }),
        _ => None,
    }
}

fn stop(reason: Option<&str>) -> Stop {
    match reason {
        Some("tool_use") => Stop::ToolUse,
        Some("max_tokens") => Stop::MaxTokens,
        Some("stop_sequence") => Stop::StopSequence,
        Some("pause_turn") => Stop::Pause,
        Some("refusal") => Stop::Refusal,
        _ => Stop::EndTurn,
    }
}

fn counted(usage: &mut Usage, value: &Value) {
    let counts = [
        ("input_tokens", &mut usage.input),
        ("output_tokens", &mut usage.output),
        ("cache_read_input_tokens", &mut usage.cache_read),
        ("cache_creation_input_tokens", &mut usage.cache_write),
    ];
    for (key, count) in counts {
        if let Some(reported) = value[key].as_u64() {
            *count = reported;
        }
    }
}

pub fn last_pass(usage: &Value) -> Option<u64> {
    let passes = usage["iterations"].as_array()?;
    let pass = passes.iter().rev().find(|pass| pass["type"] == "message")?;
    let counted = [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
        "output_tokens",
    ];
    Some(counted.iter().filter_map(|key| pass[*key].as_u64()).sum())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Forming {
    Nothing,
    Kept { index: u64 },
    Skipped { index: u64 },
}

// a streamed reply as it folds: the blocks so far and the block forming, by the provider's index
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fold {
    lane: Lane,
    model: String,
    said: Vec<Block>,
    forming: Forming,
    usage: Usage,
    prompt: Option<u64>,
    context: Option<u64>,
    stop: Option<Stop>,
    #[serde(default)]
    stop_details: Option<String>,
    overflowed: bool,
    events: u64,
}

impl events::Fold for Fold {
    type Said = Event;

    fn begun(lane: Lane) -> Fold {
        Fold {
            lane,
            model: String::new(),
            said: Vec::new(),
            forming: Forming::Nothing,
            usage: Usage::default(),
            prompt: None,
            context: None,
            stop: None,
            stop_details: None,
            overflowed: false,
            events: 0,
        }
    }

    fn event(&mut self, data: &str) -> Vec<Event> {
        self.events += 1;
        self.read(data)
    }

    fn cut(&mut self) -> Event {
        let message = format!(
            "the model's reply ended after {} events, before the model finished it",
            self.events
        );
        Event::Failed(Failure::new(Class::Dropped, message))
    }
}

/// By what each event reports, so for whoever serves these words and says no more of a summary than a turn.
impl Metered for Fold {
    fn used(&self) -> Option<Usage> {
        Some(self.usage)
    }
}

impl Fold {
    fn read(&mut self, data: &str) -> Vec<Event> {
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            let message = format!("event {} is not JSON", self.events);
            return vec![Event::Failed(Failure::new(Class::Wire, message))];
        };
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                self.started(&event["message"]);
                Vec::new()
            }
            "content_block_start" => self.block_started(&event),
            "content_block_delta" => self.block_delta(&event),
            "content_block_stop" => self.block_stopped(&event),
            "message_delta" => {
                counted(&mut self.usage, &event["usage"]);
                self.context = last_pass(&event["usage"]).or(self.context);
                match event["delta"]["stop_reason"].as_str() {
                    Some(OVERFLOWED) => self.overflowed = true,
                    reason @ Some(_) => self.stop = Some(stop(reason)),
                    None => {}
                }
                let details = &event["delta"]["stop_details"];
                if !details.is_null() {
                    self.stop_details = Some(details.to_string());
                }
                Vec::new()
            }
            "message_stop" => vec![self.stopped()],
            "error" => vec![Event::Failed(stream_failure(&event["error"]))],
            _ => Vec::new(),
        }
    }

    fn started(&mut self, message: &Value) {
        self.model = text_of(message, "model");
        self.usage = Usage::default();
        counted(&mut self.usage, &message["usage"]);
        let usage = self.usage;
        self.prompt = Some(usage.input + usage.cache_read + usage.cache_write);
    }

    fn place(&self) -> u64 {
        self.said.len() as u64 - 1
    }

    fn broken(&self, message: String) -> Vec<Event> {
        vec![Event::Failed(Failure::new(Class::Wire, message))]
    }

    fn block_started(&mut self, event: &Value) -> Vec<Event> {
        let index = event["index"].as_u64().unwrap_or_default();
        let Some(mut block) = read_block(&event["content_block"]) else {
            self.forming = Forming::Skipped { index };
            return Vec::new();
        };
        if let Block::ToolUse { input, .. } | Block::ServerToolUse { input, .. } = &mut block {
            input.clear();
        }
        let opened = match &block {
            Block::Reasoning { text, .. } => Block::Reasoning {
                text: text.clone(),
                sealed: None,
            },
            block => block.clone(),
        };
        self.said.push(block);
        self.forming = Forming::Kept { index };
        vec![Event::Block {
            index: self.place(),
            block: opened,
        }]
    }

    fn forming(&self, index: u64) -> Option<bool> {
        match self.forming {
            Forming::Kept { index: at } if at == index => Some(true),
            Forming::Skipped { index: at } if at == index => Some(false),
            Forming::Kept { .. } | Forming::Skipped { .. } | Forming::Nothing => None,
        }
    }

    fn block_delta(&mut self, event: &Value) -> Vec<Event> {
        let index = event["index"].as_u64().unwrap_or_default();
        let delta = &event["delta"];
        let kind = delta["type"].as_str().unwrap_or_default();
        match self.forming(index) {
            Some(true) => {}
            Some(false) => return Vec::new(),
            None => {
                let message = format!("a {kind} for block {index}, which is not the block forming");
                return self.broken(message);
            }
        }
        let place = self.place();
        let Some(block) = self.said.last_mut() else {
            return Vec::new();
        };
        let piece = |key: &str| delta[key].as_str().unwrap_or_default().to_owned();
        let grown = match (kind, block) {
            ("text_delta", Block::Text { text, .. }) => Some((text, piece("text"))),
            ("thinking_delta", Block::Reasoning { text, .. }) => Some((text, piece("thinking"))),
            (
                "input_json_delta",
                Block::ToolUse { input, .. } | Block::ServerToolUse { input, .. },
            ) => Some((input, piece("partial_json"))),
            ("signature_delta", Block::Reasoning { sealed, .. }) => {
                sealed.get_or_insert_default().push_str(&piece("signature"));
                return Vec::new();
            }
            ("citations_delta", Block::Text { citations, .. }) => {
                citations.push(delta["citation"].to_string());
                return Vec::new();
            }
            (_, _) => None,
        };
        let Some((grown, text)) = grown else {
            return self.broken(format!("a {kind} for block {index}, which it does not fit"));
        };
        grown.push_str(&text);
        vec![Event::Delta { index: place, text }]
    }

    fn block_stopped(&mut self, event: &Value) -> Vec<Event> {
        let index = event["index"].as_u64().unwrap_or_default();
        match self.forming(index) {
            Some(true) => {}
            Some(false) => {
                self.forming = Forming::Nothing;
                return Vec::new();
            }
            None => {
                let message = format!("block {index} stopped, which is not the block forming");
                return self.broken(message);
            }
        }
        self.forming = Forming::Nothing;
        let place = self.place();
        if let Some(Block::ToolUse { input, .. } | Block::ServerToolUse { input, .. }) =
            self.said.last_mut()
        {
            let written = match input.is_empty() {
                true => Ok(json!({})),
                false => serde_json::from_str::<Value>(input),
            };
            if let Ok(value) = written {
                *input = value.to_string();
            }
        }
        vec![Event::End { index: place }]
    }

    fn stopped(&mut self) -> Event {
        if self.overflowed {
            let message = "the conversation does not fit the model's context window: summarize the conversation or use a model with a larger context window";
            return Event::Failed(Failure::new(Class::Overflow, message));
        }
        Event::Reply(Reply {
            model: self.model.clone(),
            lane: self.lane.clone(),
            said: std::mem::take(&mut self.said),
            stop: self.stop.unwrap_or(Stop::EndTurn),
            usage: self.usage,
            prompt: self.prompt,
            context: self.context,
            stop_details: self.stop_details.take(),
        })
    }
}

fn blames_the_words(kind: &str, message: &str) -> bool {
    let said = message.to_lowercase();
    let names_a_message = said.starts_with("messages");
    let filtered = said.contains("content filtering policy");
    kind == "invalid_request_error" && (names_a_message || filtered)
}

fn stream_failure(error: &Value) -> Failure {
    let kind = error["type"].as_str().unwrap_or("error");
    let message = error["message"].as_str().unwrap_or_default();
    let class = match kind {
        "overloaded_error" | "api_error" | "rate_limit_error" => Class::Overloaded,
        _ if blames_the_words(kind, message) => Class::Refused,
        _ => Class::Provider,
    };
    let message = format!("the model's reply failed as it streamed, {kind}: {message}");
    Failure::new(class, message)
}

const ORGANIZATION_ALLOWS_NO_LOGIN: &str =
    "oauth authentication is currently not allowed for this organization";

pub fn refuses_account(status: u16, body: &[u8]) -> bool {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let said = value["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    match status {
        401 => true,
        403 => said.starts_with(ORGANIZATION_ALLOWS_NO_LOGIN),
        _ => false,
    }
}

// an answer that is no reply, as the class harness acts on: a limit names the window the provider
// says was hit and waits for its reset; `now` (seconds since the epoch) turns a `retry-after` into
// the reset where the provider names none
pub fn refused(status: u16, headers: &[(String, String)], body: &[u8], now: u64) -> Failure {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let kind = value["error"]["type"].as_str();
    let said = value["error"]["message"].as_str();
    let message = match (kind, said) {
        (Some(kind), Some(said)) => format!("the model answered {status}, {kind}: {said}"),
        _ => match page_words(body) {
            Some(page) if value.is_null() => format!("the model answered {status}: {page}"),
            _ => format!("the model answered {status}"),
        },
    };
    let invalid = kind == Some("invalid_request_error");
    let lower = said.unwrap_or_default().to_lowercase();
    let blames_a_picture = lower.contains("image") || blames_a_pdf(&lower);
    let blames_the_words = blames_the_words(kind.unwrap_or_default(), &lower);
    let seconds = |name| header(headers, name).and_then(|value| value.parse::<u64>().ok());
    let class = match status {
        400 if invalid && lower.starts_with("prompt is too long") => Class::Overflow,
        400 if invalid && blames_a_picture => Class::Pictures,
        400 if blames_the_words => Class::Refused,
        413 => Class::Pictures,
        429 => Class::Limited,
        500.. => Class::Overloaded,
        _ => Class::Provider,
    };
    let after = seconds(RETRY_AFTER).map(|after| now.saturating_add(after));
    let (limit, reset) = match class {
        Class::Limited => {
            let (limit, reset) = limit_hit(headers);
            (limit, reset.or(after))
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

/// A summary's message as it is put together out of its events.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Gather {
    lane: Lane,
    message: Value,
    events: u64,
}

impl events::Fold for Gather {
    type Said = SummaryEvent;

    fn begun(lane: Lane) -> Gather {
        Gather {
            lane,
            message: json!({ "content": [] }),
            events: 0,
        }
    }

    fn event(&mut self, data: &str) -> Vec<SummaryEvent> {
        let read = self.read(data);
        read.map(SummaryEvent::from).into_iter().collect()
    }

    fn cut(&mut self) -> SummaryEvent {
        let message = format!(
            "the summary's stream ended after {} events, before the model finished it",
            self.events
        );
        SummaryEvent::Failed(Failure::new(Class::Dropped, message))
    }
}

impl Gather {
    fn read(&mut self, data: &str) -> Option<Result<Summarized, Failure>> {
        self.events += 1;
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            let message = format!("event {} is not JSON", self.events);
            return Some(Err(Failure::new(Class::Wire, message)));
        };
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => self.message = event["message"].clone(),
            "content_block_start" => self.block_started(&event["content_block"]),
            "content_block_delta" => self.block_grown(&event["index"], &event["delta"]),
            "message_delta" => self.message_grown(&event),
            "message_stop" => return Some(summary_read(&self.lane, &self.message)),
            "error" => return Some(Err(stream_failure(&event["error"]))),
            _ => {}
        }
        None
    }

    fn content(&mut self) -> Option<&mut Vec<Value>> {
        let message = self.message.as_object_mut()?;
        let content = message.entry("content").or_insert_with(|| json!([]));
        content.as_array_mut()
    }

    fn block_started(&mut self, block: &Value) {
        if let Some(content) = self.content() {
            content.push(block.clone());
        }
    }

    fn block_grown(&mut self, index: &Value, delta: &Value) {
        if delta["type"] != "compaction_delta" {
            return;
        }
        let Some(place) = index.as_u64().and_then(|index| usize::try_from(index).ok()) else {
            return;
        };
        let block = self.content().and_then(|content| content.get_mut(place));
        let Some(Value::Object(block)) = block else {
            return;
        };
        for (key, value) in delta.as_object().into_iter().flatten() {
            let carried = key != "type" && !value.is_null();
            if carried {
                block.insert(key.clone(), value.clone());
            }
        }
    }

    fn message_grown(&mut self, event: &Value) {
        let Some(message) = self.message.as_object_mut() else {
            return;
        };
        for (key, value) in event["delta"].as_object().into_iter().flatten() {
            message.insert(key.clone(), value.clone());
        }
        let usage = message.entry("usage").or_insert_with(|| json!({}));
        let Some(usage) = usage.as_object_mut() else {
            return;
        };
        for (key, value) in event["usage"].as_object().into_iter().flatten() {
            usage.insert(key.clone(), value.clone());
        }
    }
}

fn summary_read(lane: &Lane, value: &Value) -> Result<Summarized, Failure> {
    let stopped = value["stop_reason"].as_str().unwrap_or_default();
    if stopped != "compaction" {
        let details = &value["stop_details"];
        let provider_said = match details.is_null() {
            true => String::new(),
            false => format!(", stop details {details}"),
        };
        let message = format!(
            "the model did not summarize the thread: it stopped with {stopped}{provider_said}"
        );
        let class = match stopped {
            "tool_use" => Class::Dropped,
            _ => Class::Refused,
        };
        return Err(Failure::new(class, message));
    }
    let block = &value["content"][0];
    let summarized = block["type"] == "compaction" && block["content"].is_string();
    let Some(fields) = block.as_object().filter(|_| summarized) else {
        return Err(Failure::new(
            Class::Refused,
            "the model answered no summary",
        ));
    };
    let mut present: Map<String, Value> = fields
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let tool_changes = present.remove("tool_changes");
    let changes_no_tool = tool_changes.is_none_or(|changes| changes == json!([]));
    let tokens = value["usage"]["iterations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|iteration| iteration["type"] == "compaction")
        .filter_map(|iteration| iteration["output_tokens"].as_u64())
        .sum();
    Ok(Summarized {
        model: value["model"].as_str().map(str::to_owned),
        usage: summary_usage(&value["usage"]),
        text: text_of(block, "content"),
        sealed: changes_no_tool.then(|| Value::Object(present).to_string()),
        lane: lane.clone(),
        tokens,
    })
}

/// A model's record: its context window, where the models endpoint names one.
pub fn model(record: &Value) -> Model {
    let window = record["max_input_tokens"].as_u64();
    Model {
        provider: PROVIDER.to_owned(),
        window: window.filter(|tokens| *tokens > 0),
        pictures: Some(Pictures {
            most_base64: IMAGE_BASE64,
            most_side: IMAGE_SIDE,
        }),
    }
}

pub fn summary_usage(value: &Value) -> Option<Usage> {
    summed(&value["iterations"]).or_else(|| usage_of(value))
}

fn usage_of(value: &Value) -> Option<Usage> {
    Some(Usage {
        input: value["input_tokens"].as_u64()?,
        output: value["output_tokens"].as_u64()?,
        cache_read: value["cache_read_input_tokens"]
            .as_u64()
            .unwrap_or_default(),
        cache_write: value["cache_creation_input_tokens"]
            .as_u64()
            .unwrap_or_default(),
    })
}

fn summed(iterations: &Value) -> Option<Usage> {
    let iterations = iterations.as_array().filter(|items| !items.is_empty())?;
    let mut usage = Usage::default();
    for iteration in iterations {
        let part = usage_of(iteration)?;
        usage.input = usage.input.checked_add(part.input)?;
        usage.output = usage.output.checked_add(part.output)?;
        usage.cache_read = usage.cache_read.checked_add(part.cache_read)?;
        usage.cache_write = usage.cache_write.checked_add(part.cache_write)?;
    }
    Some(usage)
}
