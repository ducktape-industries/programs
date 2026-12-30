use super::*;

#[test]
fn a_search_and_a_fetch_the_provider_ran_are_kept_as_it_wrote_them() {
    let citation = json!({
        "type": "web_search_result_location",
        "url": "https://ducktape.example",
        "title": "Ducktape",
        "encrypted_index": "Eo8BCioIAhgB",
        "cited_text": "Ducktape is a network.",
    });
    let content = json!([
        {
            "type": "server_tool_use",
            "id": "srvtoolu_1",
            "name": "web_search",
            "input": { "query": "ducktape" },
        },
        {
            "type": "web_search_tool_result",
            "tool_use_id": "srvtoolu_1",
            "content": [{
                "type": "web_search_result",
                "url": "https://ducktape.example",
                "title": "Ducktape",
                "encrypted_content": "EqgfCioIARgB",
                "page_age": null,
            }],
        },
        {
            "type": "server_tool_use",
            "id": "srvtoolu_2",
            "name": "web_fetch",
            "input": { "url": "https://ducktape.example" },
        },
        {
            "type": "web_fetch_tool_result",
            "tool_use_id": "srvtoolu_2",
            "content": {
                "type": "web_fetch_result",
                "url": "https://ducktape.example",
                "content": {
                    "type": "document",
                    "source": {
                        "type": "text",
                        "media_type": "text/plain",
                        "data": "Ducktape is a network.",
                    },
                    "title": "Ducktape",
                },
                "retrieved_at": "2026-10-18T10:00:00Z",
            },
        },
        { "type": "text", "text": "Ducktape is a network.", "citations": [citation] },
    ]);
    let reply = folded_reply(SERVER_TOOLS);
    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    let kept: Vec<Value> = reply
        .said
        .iter()
        .map(|said| match said {
            Said::ServerToolUse { id, name, input } => json!({
                "type": "server_tool_use",
                "id": id,
                "name": name,
                "input": read(input),
            }),
            Said::ServerToolResult(block) => read(block),
            Said::Cited { text, citations } => {
                let citations: Vec<Value> = citations.iter().map(|one| read(one)).collect();
                json!({ "type": "text", "text": text, "citations": citations })
            }
            other => panic!("the provider ran two tools and cited one: {other:?}"),
        })
        .collect();
    assert_eq!(Value::Array(kept), content);
    assert_eq!((reply.stop, reply.usage.output), (Stop::EndTurn, 5));
}
