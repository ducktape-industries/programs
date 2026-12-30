use model_wire::{Shown, Tool, UserBlock};
use serde_json::{Value, json};

use crate::mcp::{Heard, came_back, goes_on_under_way, heard};

fn tools() -> [Tool; 1] {
    [Tool {
        name: "post".into(),
        description: "Writes in a room".into(),
        schema: json!({ "type": "object", "properties": { "text": { "type": "string" } } }),
    }]
}

fn answered(line: Value) -> Value {
    match heard(&line.to_string(), &tools()) {
        Heard::Answer(answer) => answer,
        other => panic!("{line} is answered, not {other:?}"),
    }
}

#[test]
fn an_agent_opens_the_server_and_finds_the_tools_its_turn_has() {
    let opens = |version: &str| {
        let params = json!({ "protocolVersion": version, "capabilities": {} });
        let asked = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params });
        answered(asked)["result"]["protocolVersion"].clone()
    };
    assert_eq!(opens("2025-06-18"), "2025-06-18");
    assert_eq!(opens("2031-01-01"), "2025-11-25");
    let listed = answered(json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" }));
    assert_eq!(listed["id"], "a");
    let tool = &listed["result"]["tools"][0];
    assert_eq!(tool["name"], "post");
    assert_eq!(tool["inputSchema"], tools()[0].schema);
    let discovers = json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover" });
    assert_eq!(answered(discovers)["error"]["code"], -32601);
    let Heard::Answer(not_json) = heard("a log line", &tools()) else {
        panic!("a line that is not JSON is refused");
    };
    assert_eq!(not_json["error"]["code"], -32700);
}

#[test]
fn a_notice_is_answered_with_nothing_and_a_call_is_made_with_what_it_was_given() {
    let notice = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(heard(&notice.to_string(), &tools()), Heard::Nothing);
    let call = |arguments: Value| {
        let params = json!({ "name": "post", "arguments": arguments });
        let asked = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": params });
        heard(&asked.to_string(), &tools())
    };
    let made = |input: &str| Heard::Call {
        id: json!(3),
        name: "post".into(),
        input: input.into(),
    };
    assert_eq!(call(json!({ "text": "hi" })), made(r#"{"text":"hi"}"#));
    assert_eq!(call(Value::Null), made("{}"));
}

#[test]
fn a_result_is_told_with_its_pictures_and_whether_it_failed() {
    let result = |failed: bool| UserBlock::Result {
        call: "7-01".into(),
        failed,
        content: vec![
            Shown::Text {
                text: "two beds".into(),
            },
            Shown::Image {
                media: "image/png".into(),
                data: "aGk=".into(),
            },
        ],
    };
    let told = came_back(&json!(3), &result(false));
    assert_eq!(told["id"], 3);
    assert_eq!(told["result"]["isError"], false);
    assert_eq!(told["result"]["content"][0]["text"], "two beds");
    let picture = json!({ "type": "image", "data": "aGk=", "mimeType": "image/png" });
    assert_eq!(told["result"]["content"][1], picture);
    let told = came_back(&json!(3), &result(true));
    assert_eq!(told["result"]["isError"], true);
    let goes_on = goes_on_under_way(&json!(3), "7-01");
    assert_eq!(goes_on["result"]["isError"], false);
    let says = goes_on["result"]["content"][0]["text"].as_str().unwrap();
    assert!(says.contains("call 7-01"), "its result names it so: {says}");
}
