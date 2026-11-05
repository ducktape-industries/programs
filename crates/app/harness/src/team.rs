//! The built-in team a founder's app makes on Start: each member's name and prompt, the file its
//! configuration lives in, and the tools the founder's node serves it on their computer.
use crate::config::{Config, Pin};

pub const MEMBERS: [(&str, &str); 3] = [
    (
        "chief",
        include_str!("../../../sdk/founding/agents/chief.md"),
    ),
    ("tech", include_str!("../../../sdk/founding/agents/tech.md")),
    (
        "reviewer",
        include_str!("../../../sdk/founding/agents/reviewer.md"),
    ),
];

pub const LOCAL_TOOLS: [(&str, &str); 8] = [
    (
        "bash",
        include_str!("../../../sdk/founding/tools/bash.toml"),
    ),
    (
        "bash_background",
        include_str!("../../../sdk/founding/tools/bash_background.toml"),
    ),
    (
        "edit",
        include_str!("../../../sdk/founding/tools/edit.toml"),
    ),
    (
        "glob",
        include_str!("../../../sdk/founding/tools/glob.toml"),
    ),
    (
        "grep",
        include_str!("../../../sdk/founding/tools/grep.toml"),
    ),
    (
        "read",
        include_str!("../../../sdk/founding/tools/read.toml"),
    ),
    (
        "stop",
        include_str!("../../../sdk/founding/tools/stop.toml"),
    ),
    (
        "write",
        include_str!("../../../sdk/founding/tools/write.toml"),
    ),
];

pub const LOCAL_SERVICE: &str = "harness-extension-local";

pub const MAX_TOKENS: u32 = 32000;

pub const FOUNDERS: &str = "founders";

pub fn listens(name: &str) -> Vec<String> {
    match name {
        "chief" => vec![FOUNDERS.to_owned()],
        _ => Vec::new(),
    }
}

pub fn path(name: &str) -> String {
    format!("/shared/agents/{name}/agent.md")
}

pub fn tool_path(name: &str, tool: &str) -> String {
    format!("/home/{name}/tools/{tool}.toml")
}

pub fn configuration(name: &str, prompt: &str, provider: &str, model: &str) -> String {
    let config = Config {
        model: model.to_owned(),
        max_tokens: MAX_TOKENS,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: listens(name),
        compact_at: None,
        system: prompt.trim().to_owned(),
        single_conversation: false,
    };
    let pin = Pin {
        provider: Some(provider.to_owned()),
        ..Pin::default()
    };
    config.write(&pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_member_s_configuration_reads_back_as_its_prompt_model_and_provider() {
        for (name, prompt) in MEMBERS {
            let written = configuration(name, prompt, "anthropic", "claude-opus-5");
            let (config, pin) = Config::parse_pinned(written.as_bytes())
                .unwrap_or_else(|malformed| panic!("{name}: {malformed}"));
            assert_eq!(config.model, "claude-opus-5", "{name}");
            assert_eq!(config.max_tokens, MAX_TOKENS, "{name}");
            assert_eq!(config.system, prompt.trim(), "{name}");
            assert_eq!(pin.provider.as_deref(), Some("anthropic"), "{name}");
            assert_eq!(config.listen, listens(name), "{name}");
        }
        assert_eq!(listens("chief"), [FOUNDERS]);
        assert!(listens("tech").is_empty() && listens("reviewer").is_empty());
        assert_eq!(path("chief"), "/shared/agents/chief/agent.md");
        assert_eq!(tool_path("tech", "bash"), "/home/tech/tools/bash.toml");
    }

    #[test]
    fn each_local_tool_calls_the_local_service() {
        let calls = format!("service = \"{LOCAL_SERVICE}\"");
        for (tool, text) in LOCAL_TOOLS {
            assert!(
                text.contains(&calls),
                "{tool} does not call {LOCAL_SERVICE}"
            );
        }
    }
}
