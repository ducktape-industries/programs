//! What a service is told beside a conversation, where it has a word of its own for it: whether to think or
//! how hard, and what to keep in memory. Nothing is said of thinking where an agent's settings say nothing.
use model_wire::{Request, Thinking};
use serde_json::{Value, json};

fn thinks(request: &Request) -> Option<bool> {
    request.thinking.map(|thinking| thinking != Thinking::Off)
}

pub(crate) fn thinking(request: &Request) -> Value {
    match thinks(request) {
        None => Value::Null,
        Some(true) => json!({ "thinking": { "type": "enabled" } }),
        Some(false) => json!({ "thinking": { "type": "disabled" } }),
    }
}

pub(crate) fn thinking_up_to_max(request: &Request) -> Value {
    let mut says = thinking(request);
    if matches!(request.thinking, Some(Thinking::Xhigh | Thinking::Max)) {
        says["reasoning_effort"] = json!("max");
    }
    says
}

/// Without `clear_thinking` the service drops what the model thought before, though it is sent.
pub(crate) fn thinking_kept(request: &Request) -> Value {
    let mut says = thinking(request);
    if says.is_object() {
        says["thinking"]["clear_thinking"] = json!(false);
    }
    says
}

pub(crate) fn enable_thinking(request: &Request) -> Value {
    thinks(request).map_or(Value::Null, |thinks| json!({ "enable_thinking": thinks }))
}

pub(crate) fn reasoning_enabled(request: &Request) -> Value {
    thinks(request).map_or(
        Value::Null,
        |thinks| json!({ "reasoning": { "enabled": thinks } }),
    )
}

/// How hard to think, as a service says it that puts the word into each model's own.
fn reasoning_effort(request: &Request) -> Value {
    let effort = match request.thinking {
        None => return json!({}),
        Some(Thinking::Off) => "none",
        Some(Thinking::Low) => "low",
        Some(Thinking::Medium) => "medium",
        Some(Thinking::High) => "high",
        Some(Thinking::Xhigh) => "xhigh",
        Some(Thinking::Max) => "max",
    };
    json!({ "reasoning": { "effort": effort } })
}

/// Claude keeps in memory only what it is told to, and every other model by itself.
pub(crate) fn openrouter(request: &Request) -> Value {
    let mut says = reasoning_effort(request);
    if request.model.starts_with("anthropic/") {
        says["cache_control"] = json!({ "type": "ephemeral" });
    }
    says
}

pub(crate) fn vercel(request: &Request) -> Value {
    let mut says = reasoning_effort(request);
    says["providerOptions"] = json!({ "gateway": { "caching": "auto" } });
    says
}
