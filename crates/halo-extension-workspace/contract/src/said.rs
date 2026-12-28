//! What a tool call answered whole, as JSON an agent reads, told by the op that was sent or its tag
//! alone. `RouteTo` and `RouteAsking` return the machine's HTTP response as bytes beside its node, so
//! their schema shows no word of it.
use serde_json::{Value, json};

use crate::{Answered, PICTURE, Response, SCREENSHOT};

const ROUTE_TO: u8 = 19;
const ROUTE_ASKING: u8 = 22;

pub fn said(op: &[u8], output: &[u8]) -> Option<Value> {
    let routes = matches!(op.first(), Some(&ROUTE_TO | &ROUTE_ASKING));
    if !routes {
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

pub fn is_screenshot(response: &Response) -> bool {
    is_of(response, SCREENSHOT)
}

pub fn is_picture(response: &Response) -> bool {
    is_of(response, PICTURE)
}

fn is_of(response: &Response, media: &str) -> bool {
    let named = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .and_then(|(_, value)| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(media));
    named & (200..300).contains(&response.status)
}

#[test]
fn the_ops_that_answer_a_tool_call_are_known_by_their_tags() {
    let sent = [crate::examples::route_to(), crate::examples::route_asking()];
    let tags = sent.map(|op| abi::encode(&op)[0]);
    assert_eq!(tags, [ROUTE_TO, ROUTE_ASKING]);
}
