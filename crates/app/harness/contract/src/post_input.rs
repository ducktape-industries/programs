//! The input of the tool an agent posts with (`agents_trait::post_input`), and the message such a call
//! becomes.
pub use agents_trait::post_input::*;

/// What the id of every message a conversation posts begins with, the id of its call after it.
pub fn posts_as(conversation: u64) -> String {
    format!("harness-{conversation}-")
}

/// Whether the turn that makes this call ends with it, which a post alone says. One from before posts
/// said so says neither.
pub fn ends_turn(tool: &str, input: &serde_json::Value) -> Option<bool> {
    let said = posts(tool).then(|| input.get("ends_turn")).flatten()?;
    said.as_bool()
}

/// The id of the message a post call becomes.
pub fn message_id(conversation: u64, call: &str) -> String {
    format!("{}{call}", posts_as(conversation))
}

/// The conversation and the call whose post becomes this message.
pub fn call_of(message_id: &str) -> Option<(u64, &str)> {
    let (conversation, call) = message_id.strip_prefix("harness-")?.split_once('-')?;
    Some((conversation.parse().ok()?, call))
}

#[cfg(test)]
mod tests;
