//! What Copilot 1.0.129 says of itself, and what is made of it.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterCopilot as It;

const FOLDER: &str = "/home/ada/agents/garden";

#[test]
fn it_is_known_by_its_name() {
    let says = json!({ "agentInfo": { "name": "Copilot", "version": "1.0.129" } });
    let opening = It::opens(&says, "You tend the garden.").unwrap();
    assert!(opening.asks_first.unwrap().ends_with("#agent"));
    assert!(opening.sums_usage.0);
    let another = json!({ "agentInfo": { "name": "Gardener" } });
    assert_eq!(It::opens(&another, ""), None);
}

#[test]
fn a_step_of_no_kind_titled_by_the_server_and_its_tool_is_a_call_of_it() {
    let input = json!({ "text": "Bed 3 is dry." });
    let told = json!({
        "sessionUpdate": "tool_call", "kind": "other", "title": "ducktape-post", "rawInput": input
    });
    let called = It::calls(&told, "ducktape").unwrap();
    assert_eq!(called.tool, "post");
    assert_eq!(called.arguments, Some(input.to_string().into_bytes()));
    let with = |name: &str, value: &str| {
        let mut step = told.clone();
        step[name] = json!(value);
        step
    };
    let mut asked = told.clone();
    asked.as_object_mut().unwrap().remove("sessionUpdate");
    let of_a_command = with("kind", "execute");
    let of_another = with("title", "elsewhere-post");
    for step in [asked, of_a_command, of_another, with("rawInput", "all")] {
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn the_networks_tools_pass_by_its_own_word() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert_eq!(
        set_up.words,
        ["--acp", "--no-ask-user", "--allow-tool=ducktape"]
    );
}

#[test]
fn a_person_signs_in_by_a_code_and_the_sign_in_stays_in_its_home() {
    let set_up = It::set_up(FOLDER, "ducktape").unwrap();
    assert!(set_up.sign_in.contains("/bin/copilot login --device-code"));
    let (install, _) = set_up.install.split_once("login --device-code").unwrap();
    let kept = r#"{\"storeTokenPlaintext\":true}" > "$d/home/.copilot/settings.json""#;
    assert!(install.contains(kept), "{install}");
}
