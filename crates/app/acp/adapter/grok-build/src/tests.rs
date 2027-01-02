//! Grok Build 1.0.122's signed-out greeting, and inline tool steps as written by Grok's ACP implementation.
use crate::AcpAdapterGrokBuild as It;
use acp_adapter_trait::{Adapter, Value, json};

#[test]
fn grok_gets_the_rules_and_asks_even_if_its_launch_defaults_do_not() {
    let greeting = json!({
        "protocolVersion": 1,
        "authMethods": [{"id":"grok.com", "name":"Grok", "description":"Sign in with Grok"}],
        "_meta": {"agentVersion":"1.0.122", "grokShell":true, "defaultAuthMethodId":null}
    });
    let words = "You tend the garden.\nAsk before moving the \"roses\".";
    let opening = It::opens(&greeting, words).unwrap();
    assert_eq!(opening.asks_first, None);
    assert_eq!(
        opening.meta.unwrap(),
        json!({"rules": words, "yoloMode": false, "autoMode": false})
            .to_string()
            .into_bytes()
    );
    for other in [
        json!({}),
        json!({"_meta":{"grokShell":"true"}}),
        json!({"authMethods":greeting["authMethods"], "_meta":{"grokShell":false}}),
    ] {
        assert_eq!(It::opens(&other, words), None);
    }
}

fn dispatch(name: &str) -> Value {
    json!({"title":"use_tool", "kind":"other", "_meta":{"x.ai/tool":{
        "name":"use_tool", "namespace":"grok_build", "kind":"use_tool", "version":1, "label":"Use Tool", "read_only":false
    }}, "rawInput":{"tool_name":name, "tool_input":{"text":"The beans are up."}}})
}

#[test]
fn an_inline_call_shows_its_arguments_at_the_start_and_again_in_the_question() {
    let mut step = dispatch("ducktape__post");
    let call = It::calls(&step, "ducktape").unwrap();
    assert_eq!(call.tool, "post");
    assert_eq!(
        call.arguments,
        Some(json!({"text":"The beans are up."}).to_string().into_bytes())
    );
    step["title"] = json!("ducktape__post");
    step["rawInput"]["variant"] = json!("UseTool");
    assert_eq!(It::calls(&step, "ducktape"), Some(call));
    assert_eq!(It::calls(&step, "other"), None);
    step["title"] = json!("ducktape__post — source file: seeds");
    assert_eq!(It::calls(&step, "ducktape"), None);
}

#[test]
fn neither_a_file_read_nor_a_mixed_or_unknown_input_is_a_network_call() {
    for input in [
        json!(null),
        json!([]),
        json!({"tool_name":"ducktape__post"}),
        json!({"tool_name":"ducktape__post", "tool_input":false}),
        json!({"tool_name":"ducktape__post", "tool_input_file":"seeds"}),
        json!({"file":"seeds"}),
        json!({"source_file":"seeds"}),
        json!({"tool_name":"ducktape__post", "tool_input":{}, "file":"seeds"}),
        json!({"variant":"UseTool", "tool_name":"ducktape__post", "tool_input":{}, "tool_input_file":"seeds"}),
        json!({"variant":"UseTool", "tool_name":"ducktape__post", "tool_input":{}, "more":null}),
        json!({"variant":"MCPTool", "tool_name":"ducktape__post", "tool_input":{}}),
    ] {
        let mut step = dispatch("ducktape__post");
        step["title"] = json!("ducktape__post");
        step["rawInput"] = input;
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn only_groks_dispatcher_and_one_tool_of_this_server_count() {
    for wrong in [
        "post",
        "__post",
        "ducktape__",
        "ducktape___post",
        "ducktape__post__more",
        "ducktape__post now",
        "elsewhere__post",
    ] {
        assert_eq!(It::calls(&dispatch(wrong), "ducktape"), None);
    }
    let mut step = dispatch("ducktape__post");
    step["kind"] = json!("execute");
    assert_eq!(It::calls(&step, "ducktape"), None);
    step["kind"] = json!("other");
    step["_meta"] = json!(null);
    assert_eq!(It::calls(&step, "ducktape"), None);
    for (field, value) in [
        ("version", json!(2)),
        ("name", json!("bash")),
        ("input", json!({"command":"cat seeds"})),
        ("kind", json!("bash")),
        ("namespace", json!("mcp")),
    ] {
        let mut step = dispatch("ducktape__post");
        step["_meta"]["x.ai/tool"][field] = value;
        assert_eq!(It::calls(&step, "ducktape"), None, "{step}");
    }
}

#[test]
fn the_person_signs_in_in_the_agents_own_home_and_approves_one_file() {
    let folder = "/home/lee/agents/garden";
    let set_up = It::set_up(folder, "ducktape").unwrap();
    assert_eq!(set_up.file, format!("{folder}/bin/grok"));
    assert_eq!(set_up.folder, format!("{folder}/home"));
    assert_eq!(set_up.parts, None);
    assert_eq!(
        set_up.words,
        ["--no-auto-update", "agent", "--no-leader", "stdio"]
    );
    for line in [&set_up.install, &set_up.sign_in] {
        assert!(line.contains(&format!("cd {folder}/home && env -i HOME={folder}/home ")));
        assert!(line.contains(&format!(
            "{folder}/bin/grok --no-auto-update login --device-auth"
        )));
    }
    let line = set_up.install;
    let check = line.find("sha256sum").unwrap();
    let unpack = line.find("gzip -dc").unwrap();
    let replace = line.find("mv -f").unwrap();
    let login = line.find("login --device-auth").unwrap();
    assert!(line.contains(".set-up-for"));
    assert!(check < unpack && unpack < replace && replace < login);
    assert!(!line.contains("rm -rf bin"));
}
