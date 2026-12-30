//! What Antigravity 1.6.4 wrote, and what is made of it.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterAntigravity as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_its_name_and_told_its_place_where_it_takes_that() {
    let its = json!({ "tier": true, "systemPrompt": { "append": true } });
    let mut says = json!({
        "agentCapabilities": { "_meta": { "antigravity": its } },
        "agentInfo": { "name": "Antigravity ACP Server", "version": "1.6.4" },
    });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert_eq!(opening.asks_first.as_deref(), Some("default"));
    let meta = json!({ "antigravity": { "systemPrompt": { "append": "You tend the garden." } } });
    assert_eq!(opening.meta, Some(meta.to_string().into_bytes()));
    assert!(opening.takes_prompts_meanwhile.0);
    says["agentCapabilities"] = json!({});
    assert_eq!(It::opens(&says, "You tend the garden.").unwrap().meta, None);
    says["agentInfo"]["name"] = json!("Gardener");
    assert_eq!(It::opens(&says, "You tend the garden."), None);
}

#[test]
fn a_call_of_a_servers_tool_is_told_from_a_command_that_only_looks_like_one() {
    let of = |input| {
        json!({
            "toolCallId": "call_7", "name": "call_mcp_tool", "kind": "execute",
            "title": "MCP Tool post", "status": "pending", "rawInput": input,
        })
    };
    let input = json!({
        "Arguments": { "text": "Bed 3 is dry." }, "ServerName": "ducktape", "ToolName": "post",
    });
    let called = It::calls(&of(input), "ducktape").unwrap();
    assert_eq!(called.tool, "post");
    let arguments = br#"{"text":"Bed 3 is dry."}"#;
    assert_eq!(called.arguments.as_deref(), Some(arguments.as_slice()));
    for step in [
        of(json!({ "ServerName": "elsewhere", "ToolName": "post", "Arguments": {} })),
        of(json!({ "ServerName": "ducktape", "ToolName": "post", "CommandLine": "rm beds.md" })),
        of(json!({ "CommandLine": "rm beds.md", "WaitMsBeforeAsync": 5000 })),
    ] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn it_runs_as_one_file_and_signs_in_by_itself() {
    let set_up = It::set_up(FOLDER, "ducktape");
    assert_eq!(set_up.file, format!("{FOLDER}/bin/antigravity"));
    assert_eq!(set_up.words, ["acp", "--disable-telemetry"]);
    let sign_in = format!("{FOLDER}/bin/antigravity acp --login'");
    assert!(set_up.install.ends_with(&sign_in), "{}", set_up.install);
    assert!(set_up.sign_in.ends_with(&sign_in), "{}", set_up.sign_in);
}

#[test]
fn it_is_refused_its_own_sign_in_from_the_start() {
    let line = It::set_up(FOLDER, "ducktape").install;
    let kept = format!("{FOLDER}/home/.gemini/antigravity-cli");
    let refused = [
        format!("read_file({kept}/antigravity-oauth-token)"),
        format!("write_file({kept}/settings.json)"),
        "command(regex:(?s).*(oauth-token|[.]gemini).*)".to_owned(),
        "command(regex:.* .*(oauth-token|[.]gemini).*)".to_owned(),
        "command(regex:.* .* .* .* .* .* .* .*(oauth-token|[.]gemini).*)".to_owned(),
    ];
    let mut at = 0;
    for rule in refused {
        let found = line.find(&rule);
        assert!(found.is_some_and(|found| found > at), "{rule} in {line}");
        at = found.unwrap();
    }
    let signs_in = line.find("acp --login").unwrap();
    assert!(at < signs_in, "{line}");
}
