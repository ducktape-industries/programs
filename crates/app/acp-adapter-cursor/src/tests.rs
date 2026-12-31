//! What Cursor 2026.12.23 says of itself, and what it writes of a step by its code.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterCursor as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_how_one_signs_in_to_it() {
    let says = json!({ "authMethods": [{ "id": "cursor_login", "name": "Cursor Login" }] });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert_eq!(opening.asks_first.as_deref(), Some("agent"));
    for another in [
        json!({ "authMethods": [{ "id": "garden_login" }] }),
        json!({ "authMethods": [{ "id": "cursor_login" }], "agentInfo": { "name": "Gardener" } }),
        json!({}),
    ] {
        assert_eq!(It::opens(&another, ""), None, "{another}");
    }
}

#[test]
fn a_call_is_known_by_its_input_and_never_by_a_title() {
    let of = |input| json!({ "title": "ducktape: post", "kind": "other", "rawInput": input });
    let text = json!({ "text": "Bed 3 is dry." });
    let post = of(json!({ "providerIdentifier": "ducktape", "toolName": "post", "args": text }));
    assert_eq!(It::calls(&post, "ducktape").unwrap().tool, "post");
    for step in [
        of(json!({ "providerIdentifier": "elsewhere", "toolName": "post", "args": text })),
        of(json!({ "command": "rm beds.md" })),
        json!({ "title": "ducktape: post", "kind": "other" }),
    ] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn it_may_use_the_networks_tools_without_a_question_of_its_own() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert!(
        set_up.install.contains("Mcp(ducktape:*)"),
        "{}",
        set_up.install
    );
    let file = format!("{FOLDER}/bin/dist-package/cursor-agent");
    assert_eq!(set_up.file, file);
}
