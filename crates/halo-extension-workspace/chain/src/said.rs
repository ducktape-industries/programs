//! What a tool call answered whole, as JSON an agent reads, told by the op that was sent or its tag
//! alone. `RouteTo` and `RouteAsking` return the machine's HTTP response as bytes beside its node, so
//! their schema shows no word of it.
use ::program::implements::Called;
use serde_json::{Value, json};

use crate::{Answered, Response, is_picture, is_screenshot};

const ROUTE_TO: u8 = 19;
const ROUTE_ASKING: u8 = 22;

fn calls_a_tool(op: &[u8]) -> bool {
    match Called::read(op) {
        Some(called) => called.of == workspace_trait::NAME,
        None => matches!(op.first(), Some(&ROUTE_TO | &ROUTE_ASKING)),
    }
}

pub(crate) fn said(op: &[u8], output: &[u8]) -> Option<Value> {
    if !calls_a_tool(op) {
        return None;
    }
    let Answered { node, output } = abi::decode(output).ok()?;
    let response: Response = abi::decode(&output).ok()?;
    let mut said = json!({ "ok": true, "node": abi::hex(&node), "status": response.status });
    let shown_by_a_step = match (is_screenshot(&response), is_picture(&response)) {
        (true, _) => Some("a screenshot"),
        (_, true) => Some("a picture"),
        _ => None,
    };
    match shown_by_a_step {
        Some(what) => {
            said["unread"] = json!(format!(
                "{what}: an agent that harness runs sees it through a tool file's step, as harness's guide says under ### Calling a workspace, and nothing else shows it"
            ));
        }
        None => {
            said["body"] = serde_json::from_slice(&response.body)
                .unwrap_or_else(|_| json!(String::from_utf8_lossy(&response.body)));
        }
    }
    Some(said)
}
