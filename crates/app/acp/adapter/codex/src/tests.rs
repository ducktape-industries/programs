//! What codex-acp 2.18.0 writes of Codex 0.180.0, and what is made of it.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterCodex as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_its_name_and_asks_in_the_mode_for_a_computer_that_confines_it() {
    let says = json!({ "agentInfo": { "name": "@agentclientprotocol/codex-acp" } });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert_eq!(opening.asks_first.as_deref(), Some("external-sandbox"));
    assert_eq!(opening.meta, None);
    let another = json!({ "agentInfo": { "name": "Gardener" } });
    assert_eq!(It::opens(&another, ""), None);
}

#[test]
fn a_call_is_known_by_its_input_and_never_by_a_title() {
    let of = |input| json!({ "title": "ducktape: post", "kind": "execute", "rawInput": input });
    let text = json!({ "text": "Bed 3 is dry." });
    let post = of(json!({ "server": "ducktape", "tool": "post", "arguments": text }));
    assert_eq!(It::calls(&post, "ducktape").unwrap().tool, "post");
    for step in [
        of(json!({ "server": "elsewhere", "tool": "post", "arguments": text })),
        of(json!({ "command": "rm beds.md", "cwd": FOLDER })),
    ] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn it_starts_on_its_own_node_and_is_told_that_it_runs_confined() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert_eq!(set_up.file, format!("{FOLDER}/bin/start/codex-acp"));
    assert_eq!(set_up.parts, Some(format!("{FOLDER}/bin")));
    let starts = format!("exec {FOLDER}/bin/node {FOLDER}/bin/codex-acp/dist/index.js");
    for part in ["CODEX_ACP_EXTERNAL_SANDBOX", "CODEX_PATH", &starts] {
        assert!(set_up.install.contains(part), "{}", set_up.install);
    }
}
