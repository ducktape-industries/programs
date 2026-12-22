use crate::Awaited;
use abi::role::halo::http::{Head, Method};
use serde_json::Value;

pub(crate) const VERSION: &str = "2023-06-01";
pub(crate) const COMPACTION_BETA: &str = "compact-2026-09-04";

pub fn messages_head() -> Head {
    let headers = vec![
        ("anthropic-version".into(), VERSION.into()),
        ("content-type".into(), "application/json".into()),
        ("anthropic-beta".into(), COMPACTION_BETA.into()),
    ];
    Head {
        method: Method::Post,
        target: "/v1/messages".into(),
        headers,
    }
}

pub fn messages_model(name: &str) -> Head {
    Head {
        method: Method::Get,
        target: format!("/v1/models/{name}"),
        headers: vec![("anthropic-version".into(), VERSION.into())],
    }
}

pub(crate) fn awaited(asked: &Head) -> Option<Awaited> {
    if let Some(name) = asked.target.strip_prefix("/v1/models/")
        && *asked == messages_model(name)
    {
        return Some(Awaited::Window {
            name: name.to_owned(),
        });
    }
    (*asked == messages_head()).then_some(Awaited::Summary)
}

pub(crate) fn summary_words(block: &str) -> String {
    serde_json::from_str::<Value>(block)
        .ok()
        .and_then(|value| value["content"].as_str().map(str::to_owned))
        .unwrap_or_else(|| block.to_owned())
}
