//! This network's tools as the MCP server an agent starts beside itself: `ducktape relay`, which hands
//! each line the agent writes to it here and writes back what is answered. What a tool does is not known
//! here: a call goes out in the answer that is forming, and whoever asked for the turn runs it.
use acp::SERVER;
use model_wire::{Shown, Tool, UserBlock};
use serde_json::{Value, json};

const COMMAND: &str = "ducktape";
const RELAY: &str = "relay";
/// Those whose tools read as they do here, the newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const UNKNOWN_METHOD: i64 = -32601;
const NOT_JSON: i64 = -32700;
const LISTS: &str = "tools/list";
pub(crate) const COMMANDS_ALONE: &str =
    "here `ducktape` only relays the lines of an MCP server: `ducktape relay`";

#[derive(Debug, PartialEq)]
pub(crate) enum Heard {
    Nothing,
    Answer(Value),
    Call {
        id: Value,
        name: String,
        input: String,
    },
}

/// How an agent is told to start it, for `mcpServers` of the Agent Client Protocol.
pub(crate) fn server() -> Value {
    json!({ "name": SERVER, "command": COMMAND, "args": [RELAY], "env": [] })
}

fn answered(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub(crate) fn refused(id: &Value, code: i64, why: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
}

/// The line that a `ducktape` beside the agent hands on. None: it was started for something else.
pub(crate) fn line_of(ask: &[u8]) -> Option<String> {
    let ask: Value = serde_json::from_slice(ask).unwrap_or_default();
    ask["line"].as_str().map(str::to_owned)
}

/// Whether a line asks for the tools, which a turn alone knows.
pub(crate) fn asks_for_the_tools(line: &str) -> bool {
    let said: Value = serde_json::from_str(line).unwrap_or_default();
    said["method"] == LISTS
}

/// What the agent's line to the server asks; a notice asks nothing.
pub(crate) fn heard(line: &str, tools: &[Tool]) -> Heard {
    let Ok(said) = serde_json::from_str::<Value>(line) else {
        return Heard::Answer(refused(&Value::Null, NOT_JSON, "the line is not JSON"));
    };
    let asked = said["method"].as_str().zip(said.get("id"));
    let Some((method, id)) = asked else {
        return Heard::Nothing;
    };
    let params = &said["params"];
    Heard::Answer(match method {
        "initialize" => {
            let theirs = params["protocolVersion"].as_str();
            let spoken = PROTOCOLS.iter().find(|spoken| Some(**spoken) == theirs);
            let opened = json!({
                "protocolVersion": spoken.unwrap_or(&PROTOCOLS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") },
            });
            answered(id, opened)
        }
        "ping" => answered(id, json!({})),
        LISTS => {
            let listed: Vec<Value> = tools.iter().map(listed).collect();
            answered(id, json!({ "tools": listed }))
        }
        "tools/call" => {
            let input = match &params["arguments"] {
                Value::Null => json!({}),
                arguments => arguments.clone(),
            };
            return Heard::Call {
                id: id.clone(),
                name: params["name"].as_str().unwrap_or_default().to_owned(),
                input: input.to_string(),
            };
        }
        _ => refused(id, UNKNOWN_METHOD, "this server has tools alone"),
    })
}

fn listed(tool: &Tool) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "inputSchema": tool.schema,
    })
}

fn words(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn shows(shown: &Shown) -> Value {
    match shown {
        Shown::Text { text } => words(text),
        Shown::Image { media, data } if media.starts_with("image/") => {
            json!({ "type": "image", "data": data, "mimeType": media })
        }
        Shown::Image { media, data } => json!({
            "type": "resource",
            "resource": { "uri": "ducktape:attachment", "mimeType": media, "blob": data },
        }),
        Shown::Kept { .. } => words("(A picture that can't be shown here.)"),
    }
}

/// The server's answer to a call, from the result as harness writes one.
pub(crate) fn came_back(id: &Value, result: &UserBlock) -> Value {
    let (failed, content) = match result {
        UserBlock::Result {
            failed, content, ..
        } => (*failed, content.iter().map(shows).collect()),
        _ => (true, vec![words("What came back is no result of a tool.")]),
    };
    answered(id, json!({ "content": content, "isError": failed }))
}

/// The answer to a call that was not made, and why.
pub(crate) fn not_made(id: &Value, why: &str) -> Value {
    answered(id, json!({ "content": [words(why)], "isError": true }))
}

pub(crate) fn goes_on_under_way(id: &Value, call: &str) -> Value {
    let text = format!(
        "This goes on as call {call}, and is not done yet. Don't make it again: what comes of it is told to you by itself. Go on with what doesn't need it. Where nothing is left to do before it, end here without a word about waiting, and you are told as soon as it is there."
    );
    let content = [words(&text)];
    answered(id, json!({ "content": content, "isError": false }))
}
