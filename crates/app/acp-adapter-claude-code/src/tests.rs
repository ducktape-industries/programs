//! What Claude Code wrote through claude-agent-acp 0.120.1, and what is made of it.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterClaudeCode as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_its_name_and_asks_first_in_a_mode_it_does_not_start_in() {
    let says = json!({
        "agentInfo": { "name": "@agentclientprotocol/claude-agent-acp", "version": "0.120.1" },
    });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert_eq!(opening.asks_first.as_deref(), Some("default"));
    assert_eq!(opening.meta, None);
    assert!(!opening.takes_prompts_meanwhile.0, "it is steered");
    let another = json!({ "agentInfo": { "name": "Gardener" } });
    assert_eq!(It::opens(&another, ""), None);
}

#[test]
fn a_call_is_known_by_the_name_of_its_tool_and_never_by_a_title() {
    let of = |name: &str, title: &str, input| {
        json!({
            "toolCallId": "toolu_1", "name": name, "status": "pending", "rawInput": input,
            "title": title, "kind": "other", "content": [],
        })
    };
    let input = json!({ "text": "Bed 3 is dry." });
    let post = of("mcp__ducktape__post", "ducktape: post", input.clone());
    let called = It::calls(&post, "ducktape").unwrap();
    assert_eq!(called.tool, "post");
    assert_eq!(called.arguments, Some(input.to_string().into_bytes()));
    let still_written = of(
        "mcp__ducktape__files_read",
        "ducktape: files_read",
        json!({}),
    );
    let called = It::calls(&still_written, "ducktape").unwrap();
    assert_eq!(called.tool, "files_read");
    let mut unnamed = of("", "mcp__ducktape__post", input.clone());
    unnamed.as_object_mut().unwrap().remove("name");
    for step in [
        unnamed,
        of(
            "Bash",
            "mcp__ducktape__post",
            json!({ "command": "rm beds.md" }),
        ),
        of("mcp__elsewhere__post", "elsewhere: post", input.clone()),
        of("mcp__ducktapes__post", "ducktapes: post", input),
    ] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn it_needs_the_product_beside_the_file_that_starts() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert_eq!(set_up.file, format!("{FOLDER}/bin/claude-agent-acp"));
    assert_eq!(set_up.parts, Some(format!("{FOLDER}/bin")));
    let sign_in = format!("{FOLDER}/bin/claude auth login'");
    assert!(set_up.install.ends_with(&sign_in), "{}", set_up.install);
    assert!(set_up.sign_in.ends_with(&sign_in), "{}", set_up.sign_in);
}

#[test]
fn it_is_shown_pdfs_alone_as_large_together_as_one_answer_takes() {
    let reads = It::about().reads.0.unwrap().read().unwrap();
    assert_eq!(reads.media, ["application/pdf"]);
    assert_eq!(reads.most, 11 * 1024 * 1024);
}
