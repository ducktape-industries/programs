//! What Antigravity 1.6.4 wrote, and what is made of it.
use acp_adapter_trait::{Adapter, Lasts, Limit, json};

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

/// Its answer to `/usage`, with these lines under its two kinds of models.
fn usage(gemini: [&str; 2], others: [&str; 2]) -> String {
    let [weekly, five_hours] = gemini;
    let [others_weekly, others_five_hours] = others;
    format!(
        "### Session\n- Context: 0 / 1000000 tokens (0%)\n- Total tokens: 0\n\n### Quota\n- **Gemini Models**\n  - Weekly Limit Remaining: {weekly}\n  - Five Hour Limit Remaining: {five_hours}\n- **Claude and GPT models**\n  - Weekly Limit Remaining: {others_weekly}\n  - Five Hour Limit Remaining: {others_five_hours}\n"
    )
}

#[test]
fn how_much_of_its_plan_is_used_is_read_from_its_answer_to_usage() {
    let its = json!({ "agentInfo": { "name": "Antigravity ACP Server" } });
    let opening = It::opens(&its, "").unwrap();
    assert_eq!(opening.asks_left.0.as_deref(), Some("/usage"));
    let answer = usage(
        [
            "88% (resets 2027-01-04 09:30 UTC)",
            "66% (resets 2026-12-30 14:10 UTC)",
        ],
        ["100%", "100%"],
    );
    let limit = |name: &str, part: &str, minutes, used, resets| Limit {
        name: Some(name.into()),
        part: Some(part.into()),
        lasts: Some(Lasts::Minutes(minutes)),
        used,
        resets,
    };
    let (weekly, five_hours) = ("Weekly Limit", "Five Hour Limit");
    let (gemini, others) = ("Gemini Models", "Claude and GPT models");
    let read = [
        limit(weekly, gemini, 10_080, 120_000, Some(1_799_055_000_000)),
        limit(five_hours, gemini, 300, 340_000, Some(1_798_639_800_000)),
        limit(weekly, others, 10_080, 0, None),
        limit(five_hours, others, 300, 0, None),
    ];
    assert_eq!(It::left(&answer).unwrap(), read);
}

#[test]
fn a_usage_it_does_not_tell_or_tells_another_way_is_read_as_none() {
    let whole = ["100%", "100%"];
    for says in ["88% left", "plenty (88%)", "88% (resets tomorrow)", "888%"] {
        assert_eq!(It::left(&usage([says, "100%"], whole)), None, "{says}");
    }
    let unavailable = ["quota info unavailable"; 2];
    assert_eq!(It::left(&usage(unavailable, unavailable)), None);
    assert_eq!(It::left(&usage(unavailable, whole)).unwrap().len(), 2);
    assert_eq!(It::left("I can't tell."), None);
    assert_eq!(It::left(""), None);
}

/// It closes a server that writes it a longer line, with every tool the agent has here.
const LONGEST_LINE: u64 = 16 * 1024 * 1024;

#[test]
fn the_files_of_an_answer_fit_the_line_it_comes_in() {
    let reads = It::about().reads.0.unwrap().read().unwrap();
    assert!(reads.reads("video/quicktime"));
    assert!(reads.hears());
    let as_base64 = reads.most.div_ceil(3) * 4;
    let beside_it = 1024 * 1024;
    assert!(as_base64 + beside_it < LONGEST_LINE);
}
