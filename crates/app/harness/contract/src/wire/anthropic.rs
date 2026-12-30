//! A summary of before the harness wire, as Anthropic wrote it. Conversations keep such ones.
use serde_json::Value;

pub(crate) fn summary_words(block: &str) -> String {
    serde_json::from_str::<Value>(block)
        .ok()
        .and_then(|value| value["content"].as_str().map(str::to_owned))
        .unwrap_or_else(|| block.to_owned())
}
