use super::conversation::tells;
use super::*;
use serde_json::json;

fn searched_and_fetched() -> Vec<Said> {
    let search = json!({
        "type": "web_search_tool_result",
        "tool_use_id": "srvtoolu_01",
        "content": [
            {
                "type": "web_search_result",
                "url": "https://status.example.com",
                "title": "Status",
                "encrypted_content": "e1",
            },
            {
                "type": "web_search_result",
                "url": "https://blog.example.com/timeouts",
                "title": "Timeouts",
                "encrypted_content": "e2",
            },
        ],
    });
    let fetch = json!({
        "type": "web_fetch_tool_result",
        "tool_use_id": "srvtoolu_02",
        "content": {
            "type": "web_fetch_result",
            "url": "https://blog.example.com/timeouts",
            "content": {
                "type": "document",
                "source": { "type": "text", "media_type": "text/plain", "data": "Fail fast." },
                "title": "Timeouts",
            },
            "retrieved_at": "2026-10-18T10:00:00Z",
        },
    });
    let citation = json!({
        "type": "web_search_result_location",
        "url": "https://blog.example.com/timeouts",
        "title": "Timeouts",
        "encrypted_index": "i1",
        "cited_text": "Fail fast.",
    });
    vec![
        Said::ServerToolUse {
            id: "srvtoolu_01".into(),
            name: "web_search".into(),
            input: r#"{"query":"payments timeout"}"#.into(),
        },
        Said::ServerToolResult(search.to_string()),
        Said::ServerToolUse {
            id: "srvtoolu_02".into(),
            name: "web_fetch".into(),
            input: r#"{"url":"https://blog.example.com/timeouts"}"#.into(),
        },
        Said::ServerToolResult(fetch.to_string()),
        Said::Cited {
            text: "A timeout under a second fails fast.".into(),
            citations: vec![citation.to_string()],
        },
    ]
}

#[test]
fn a_search_and_a_fetch_read_as_what_they_did_and_found() {
    let mut net = Net::default();
    let turn = Body::Turn {
        model: "claude-sonnet-5-5".into(),
        config: SNAPSHOT,
        said: searched_and_fetched(),
        stop: Stop::EndTurn,
        usage: Usage::default(),
    };
    net.frames.push((7, frame(4, turn)));
    net.threads[0].frames = 4;
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    presses(&mut cx, &["work-1"]);
    tells(&cx, "step-4-0", &["Web search", "payments timeout"]);
    tells(&cx, "step-4-1", &["Web fetch", "blog.example.com/timeouts"]);
    let wrote = [
        "Written but not sent",
        "A timeout under a second fails fast.",
        "Sources: Timeouts",
    ];
    tells(&cx, "moment-4-0", &wrote);
    presses(&mut cx, &["step-4-0-press"]);
    let unfolded = ["Sent", "query", "payments timeout", "Came back", "Status"];
    tells(&cx, "step-4-0", &unfolded);
}
