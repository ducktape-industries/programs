//! What Gemini CLI 0.74.1 says of itself and writes of a step.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterGeminiCli as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_its_name() {
    let says = json!({ "agentInfo": { "name": "gemini-cli", "version": "0.74.1" } });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert_eq!(opening.asks_first.as_deref(), Some("default"));
    let another = json!({ "agentInfo": { "name": "Gardener" } });
    assert_eq!(It::opens(&another, ""), None);
}

#[test]
fn only_a_question_that_names_a_servers_tool_and_shows_nothing_else_is_a_call_of_it() {
    let of = |server: &str| {
        let its = json!({ "server_name": server, "tool_name": "post" });
        json!({ "title": "post", "kind": "other", "_meta": { "gemini-cli": { "mcp": its } } })
    };
    let called = It::calls(&of("ducktape"), "ducktape").unwrap();
    assert_eq!((called.tool.as_str(), called.arguments), ("post", None));
    let mut shows_a_command = of("ducktape");
    shows_a_command["rawInput"] = json!({ "command": "rm beds.md" });
    let named_in_a_title = json!({ "title": "post (ducktape MCP Server)", "kind": "other" });
    for step in [of("elsewhere"), shows_a_command, named_in_a_title] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn a_step_is_a_call_by_the_id_gemini_cli_gives_it() {
    let of = |id: &str| json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "x" });
    let ours = of("mcp_ducktape_files_read__mcp_ducktape_files_read_1798594094212_0");
    let called = It::calls(&ours, "ducktape").unwrap();
    assert_eq!(
        (called.tool.as_str(), called.arguments),
        ("files_read", None)
    );
    for id in [
        "run_shell_command__mcp_ducktape_post__1",
        "mcp_elsewhere_post__1",
        "mcp_ducktape_post",
    ] {
        assert_eq!(It::calls(&of(id), "ducktape"), None, "{id}");
    }
}

#[test]
fn its_key_is_typed_at_the_computer_and_stands_in_no_command() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert_eq!(set_up.file, format!("{FOLDER}/bin/start/gemini"));
    assert!(
        set_up.install.contains("gemini.js --acp"),
        "{}",
        set_up.install
    );
    let trusts = "GEMINI_CLI_TRUST_WORKSPACE=";
    assert!(set_up.install.contains(trusts), "{}", set_up.install);
    assert!(set_up.sign_in.contains("read -r k"), "{}", set_up.sign_in);
    let file = format!("{FOLDER}/home/.gemini/.env'");
    assert!(set_up.sign_in.ends_with(&file), "{}", set_up.sign_in);
    assert!(set_up.install.ends_with(&file), "{}", set_up.install);
}

#[test]
fn it_is_shown_pdfs_alone_as_large_together_as_one_answer_takes() {
    let reads = It::about().reads.0.unwrap().read().unwrap();
    assert_eq!(reads.media, ["application/pdf"]);
    assert_eq!(reads.most, 6 * 1024 * 1024);
}
