//! What OpenCode 2.7.0 wrote, and what is made of it.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterOpencode as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_its_name_and_has_no_mode_that_asks() {
    let says = json!({ "agentInfo": { "name": "OpenCode", "version": "2.7.0" } });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert_eq!((opening.asks_first, opening.meta), (None, None));
    let another = json!({ "agentInfo": { "name": "Gardener" } });
    assert_eq!(It::opens(&another, ""), None);
}

#[test]
fn a_call_is_known_by_the_name_of_its_tool_and_never_by_a_title() {
    let of = |name: &str, title: &str, input| {
        json!({
            "toolCallId": "9aef", "name": name, "title": title, "kind": "other",
            "status": "pending", "rawInput": input,
        })
    };
    let path = json!({ "path": "beds.md" });
    let read = of("ducktape_files_read", "ducktape_files_read", path.clone());
    let called = It::calls(&read, "ducktape").unwrap();
    assert_eq!(called.tool, "files_read");
    assert_eq!(called.arguments, Some(path.to_string().into_bytes()));
    for step in [
        of(
            "shell",
            "ducktape_files_read",
            json!({ "command": "rm beds.md" }),
        ),
        of("elsewhere_files_read", "elsewhere_files_read", path.clone()),
        of("ducktapes", "ducktapes", path),
    ] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn it_is_told_to_ask_where_it_cannot_change_that() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert_eq!(set_up.file, format!("{FOLDER}/bin/start/opencode"));
    let (start, _) = set_up.install.split_once("mv new bin").unwrap();
    assert!(start.contains("OPENCODE_CONFIG_CONTENT"), "{start}");
    assert!(start.contains(r#"\"ducktape_*\""#), "{start}");
}

#[test]
fn the_search_service_is_named_before_approval_but_each_search_still_asks() {
    let line = It::set_up(FOLDER, "ducktape").unwrap().install;
    let (start, notice) = line.split_once("mv new bin").unwrap();
    assert!(It::about().terms.contains("searches to Exa"));
    assert!(notice.contains("searches to Exa"));
    assert!(start.contains(r#"\"websearch\":{\"provider\":\"exa\"}"#));
    assert!(start.contains(r#"\"action\":\"*\",\"effect\":\"ask\",\"resource\":\"*\""#));
    assert!(!start.contains(r#"\"action\":\"websearch\""#));
    assert!(start.contains(r#"\"action\":\"question\",\"effect\":\"deny\""#));
}

#[test]
fn it_is_shown_pdfs_alone_as_large_together_as_its_own_events_take() {
    let reads = It::about().reads.0.unwrap().read().unwrap();
    assert_eq!(reads.media, ["application/pdf"]);
    assert_eq!(reads.most, 6 * 1024 * 1024);
}
