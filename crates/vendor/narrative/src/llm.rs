//! LLM seams. narrative carries no model client: an embedder supplies the
//! model, by implementing a trait directly or by wrapping its own wire.
//! - [`Llm`]: the Messages-shaped chat the agent's tool loop runs on.
//! - [`Harvest`]: the request callback the structured-output roles
//!   (harvest, redistill, digest, replay) call — system, prompt and an
//!   optional schema in, text out. Every `Llm` is one.
//!
//! Implementations here: `MockLlm` (scripted/auto responses for tests and
//! offline sim runs) and `Callback` (any closure).

use std::cell::RefCell;
use std::collections::VecDeque;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub system: String,
    /// Full API message objects ({"role": ..., "content": ...}).
    pub messages: Vec<Value>,
    pub tools: Vec<ToolDef>,
    /// When set, the request uses structured output (output_config.format)
    /// and the first text block is guaranteed to be valid JSON for the schema.
    pub output_schema: Option<Value>,
    pub max_tokens: u32,
    pub thinking: bool,
}

#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub content: Vec<Value>,
    pub stop_reason: String,
    pub usage: Usage,
}

/// The provider's token accounting for one call — zero when the transport
/// carries none (the mock).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cache_read_input_tokens += other.cache_read_input_tokens;
        self.cache_creation_input_tokens += other.cache_creation_input_tokens;
    }
}

impl ChatResponse {
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("")
    }

    /// (tool_use_id, name, input)
    pub fn tool_uses(&self) -> Vec<(String, String, Value)> {
        self.content
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| {
                (
                    b["id"].as_str().unwrap_or_default().to_string(),
                    b["name"].as_str().unwrap_or_default().to_string(),
                    b["input"].clone(),
                )
            })
            .collect()
    }
}

pub trait Llm {
    fn chat(&self, req: &ChatRequest) -> Result<ChatResponse>;
    fn label(&self) -> String;
}

/// One structured-output call: everything a harvester role sends.
#[derive(Debug, Clone)]
pub struct Request {
    pub system: String,
    /// The one user message.
    pub prompt: String,
    /// The JSON schema the answer must match, for a wire that enforces it;
    /// the prompt carries the contract either way.
    pub output_schema: Option<Value>,
    pub max_tokens: u32,
}

/// What came back: the text, and the stop word and token count when the
/// implementation knows them.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub text: String,
    pub stop_reason: String,
    pub usage: Usage,
}

/// The request callback the harvester roles call. They know no wire: an
/// implementation turns the request into whatever its model speaks.
pub trait Harvest {
    fn ask(&self, req: &Request) -> Result<Reply>;
}

/// A chat model harvests by taking the request as one user message.
impl<T: Llm + ?Sized> Harvest for T {
    fn ask(&self, req: &Request) -> Result<Reply> {
        let resp = self.chat(&ChatRequest {
            system: req.system.clone(),
            messages: vec![json!({"role": "user", "content": req.prompt})],
            tools: Vec::new(),
            output_schema: req.output_schema.clone(),
            max_tokens: req.max_tokens,
            thinking: false,
        })?;
        Ok(Reply { text: resp.text(), stop_reason: resp.stop_reason, usage: resp.usage })
    }
}

/// A closure as the harvester — the request in, the answer's text out.
pub struct Callback<F>(pub F);

impl<F: Fn(&Request) -> Result<String>> Harvest for Callback<F> {
    fn ask(&self, req: &Request) -> Result<Reply> {
        Ok(Reply { text: (self.0)(req)?, ..Reply::default() })
    }
}

// ---------------------------------------------------------------------------
// Mock — scripted for tests, auto-echo for offline REPL driving
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MockLlm {
    /// Each entry is a full `content` array consumed in order.
    script: RefCell<VecDeque<Value>>,
}

impl MockLlm {
    pub fn scripted(contents: Vec<Value>) -> Self {
        MockLlm { script: RefCell::new(contents.into()) }
    }

    pub fn push(&self, content: Value) {
        self.script.borrow_mut().push_back(content);
    }

    fn last_user_text(req: &ChatRequest) -> String {
        for m in req.messages.iter().rev() {
            if m["role"] != "user" {
                continue;
            }
            if let Some(s) = m["content"].as_str() {
                return s.to_string();
            }
            if let Some(blocks) = m["content"].as_array() {
                let texts: Vec<&str> = blocks
                    .iter()
                    .filter(|b| b["type"] == "text")
                    .filter_map(|b| b["text"].as_str())
                    .collect();
                if !texts.is_empty() {
                    // Skip injected <recall> blocks; the raw message is last.
                    return texts.last().unwrap_or(&"").to_string();
                }
            }
        }
        String::new()
    }
}

impl Llm for MockLlm {
    fn chat(&self, req: &ChatRequest) -> Result<ChatResponse> {
        if let Some(content) = self.script.borrow_mut().pop_front() {
            let stop = if content
                .as_array()
                .map(|a| a.iter().any(|b| b["type"] == "tool_use"))
                .unwrap_or(false)
            {
                "tool_use"
            } else {
                "end_turn"
            };
            return Ok(ChatResponse {
                content: content.as_array().cloned().unwrap_or_default(),
                stop_reason: stop.to_string(),
                usage: Usage::default(),
            });
        }
        // Unscripted: auto-behavior good enough to drive the loop offline.
        if req.output_schema.is_some() {
            let raw = Self::last_user_text(req);
            // Redistill prompts carry the distillant header; echo the current
            // line back ("already fresh") so auto-consolidation is a
            // visible no-op offline instead of a parse error.
            if let Some(line) = raw.lines().find_map(|l| l.strip_prefix("Current line: ")) {
                let out = json!({
                    "line": line, "routing": [],
                    "distillants": [], "moves": [], "merge_leaves": []
                });
                return Ok(ChatResponse {
                    content: vec![json!({"type": "text", "text": out.to_string()})],
                    stop_reason: "end_turn".to_string(),
                    usage: Usage::default(),
                });
            }
            // Digest prompts carry the stream headers; answer with a marked
            // mock summary (must not start with the mechanical "[digest of "
            // marker, or the polish trigger would re-fire forever).
            if raw.starts_with("# Stream period to digest")
                || raw.starts_with("# Mechanical digest to polish")
            {
                let first = raw.lines().nth(1).unwrap_or("").chars().take(120).collect::<String>();
                let out = json!({"text": format!("[mock digest] {first}")});
                return Ok(ChatResponse {
                    content: vec![json!({"type": "text", "text": out.to_string()})],
                    stop_reason: "end_turn".to_string(),
                    usage: Usage::default(),
                });
            }
            // Harvest prompts end with "# Turn to harvest\nUser: ...".
            let text = raw
                .rsplit_once("# Turn to harvest")
                .and_then(|(_, turn)| {
                    turn.lines().find_map(|l| l.strip_prefix("User: ")).map(str::to_string)
                })
                .unwrap_or(raw);
            let snippet: String = text.chars().take(120).collect();
            let ops = json!({
                "distillants": [], "states": [], "dispositions": [], "aliases": [], "distills": [],
                "episodes": [{"text": format!("User said: {snippet}"), "tags": []}]
            });
            return Ok(ChatResponse {
                content: vec![json!({"type": "text", "text": ops.to_string()})],
                stop_reason: "end_turn".to_string(),
                usage: Usage::default(),
            });
        }
        Ok(ChatResponse {
            content: vec![json!({"type": "text", "text": "[mock] noted."})],
            stop_reason: "end_turn".to_string(),
            usage: Usage::default(),
        })
    }

    fn label(&self) -> String {
        "mock".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_text_concatenates_text_blocks() {
        let r = ChatResponse {
            content: vec![
                json!({"type": "thinking", "thinking": ""}),
                json!({"type": "text", "text": "a"}),
                json!({"type": "text", "text": "b"}),
            ],
            stop_reason: "end_turn".into(),
            usage: Usage::default(),
        };
        assert_eq!(r.text(), "ab");
    }

    #[test]
    fn mock_auto_harvest_emits_valid_ops_json() {
        let m = MockLlm::default();
        let req = ChatRequest {
            system: String::new(),
            messages: vec![json!({"role": "user", "content": "hello there"})],
            tools: vec![],
            output_schema: Some(json!({"type": "object"})),
            max_tokens: 100,
            thinking: false,
        };
        let r = m.chat(&req).unwrap();
        let v: Value = serde_json::from_str(&r.text()).unwrap();
        assert!(v["episodes"].is_array());
        assert!(v["episodes"][0]["text"].as_str().unwrap().contains("hello there"));
    }

    #[test]
    fn mock_auto_redistill_echoes_current_distillant() {
        let m = MockLlm::default();
        let body = "Distillant: money (label: Money)\nCurrent line: Accounts, obligations.\nCurrent routing: rent\n\nLeaves:\n(none)\n";
        let req = ChatRequest {
            system: String::new(),
            messages: vec![json!({"role": "user", "content": body})],
            tools: vec![],
            output_schema: Some(json!({"type": "object"})),
            max_tokens: 100,
            thinking: false,
        };
        let r = m.chat(&req).unwrap();
        let v: Value = serde_json::from_str(&r.text()).unwrap();
        assert_eq!(v["line"], "Accounts, obligations.");
        assert!(v["distillants"].as_array().unwrap().is_empty());
    }

    fn harvest_request(prompt: &str) -> Request {
        Request {
            system: "contract".into(),
            prompt: prompt.into(),
            output_schema: Some(json!({"type": "object"})),
            max_tokens: 100,
        }
    }

    #[test]
    fn a_chat_model_harvests_with_one_user_message() {
        let m = MockLlm::scripted(vec![json!([{"type": "text", "text": "{}"}])]);
        let reply = m.ask(&harvest_request("turn")).unwrap();
        assert_eq!((reply.text.as_str(), reply.stop_reason.as_str()), ("{}", "end_turn"));
    }

    #[test]
    fn a_closure_harvests_with_the_request_it_was_handed() {
        let harvester = Callback(|req: &Request| Ok(format!("{}|{}|{}", req.system, req.prompt, req.max_tokens)));
        let reply = harvester.ask(&harvest_request("turn")).unwrap();
        assert_eq!(reply.text, "contract|turn|100");
    }
}
