//! One or more inputs for each tool of the catalog, as a model writes them: objects, arrays and
//! nested values, optional fields given as null, and text with quotes, apostrophes, backslashes,
//! newlines, control and astral characters, and braces that look like JSON.
use serde_json::{Value, json};

const PROSE: &str =
    "it's \"done\", isn't it? {\"no\": 'json'} \\ back\\slash\n\tnext line \u{1} 🦆 é";
const SNAPSHOT: &str = "98a5fde1bf22a27388b9315268fdf09513cbc3f645c46e6fe1d2ea2a0951c1d1";
const COMMIT: &str = "c1e03779c882b9fdeeb3eff411653c54c23fdd37";

pub(super) fn all() -> Vec<(&'static str, Vec<Value>)> {
    vec![
        (
            "network_search",
            vec![
                json!({ "texts": ["locker"] }),
                json!({ "texts": ["사물함", "it's a \"locker\"", PROSE] }),
            ],
        ),
        (
            "gather",
            vec![
                json!({"calls":[]}),
                json!({"calls":[{"tool":"network_account","input":{"number":21}}]}),
            ],
        ),
        (
            "image_view",
            vec![
                json!({ "path": "/shared/qa/it's \"shot\".png" }),
                json!({ "path": "/a.png", "snapshot": SNAPSHOT }),
                json!({ "path": "/a.png", "snapshot": null }),
            ],
        ),
        (
            "image_generate",
            vec![
                json!({ "prompt": "a duck's \"pond\" at dusk\n🦆" }),
                json!({ "prompt": PROSE, "size": "1024x1024", "quality": "high", "background": null }),
                json!({ "prompt": "a duck", "provider": "google", "aspect_ratio": "16:9", "size": "2K" }),
            ],
        ),
        (
            "post",
            vec![
                json!({ "at": { "resource": { "program": "chat", "kind": "room", "id": "j-066" } }, "ends_turn": true, "text": PROSE }),
                json!({ "at": { "resource": { "program": "chat", "kind": "room", "id": "j-066" } }, "reply_to": 18446744073709551615u64, "ends_turn": false, "text": "**md** `code` <@17> @chief\n\n```json\n{\"op\": [1, 2]}\n```" }),
                json!({ "at": { "resource": { "program": "chat", "kind": "room", "id": "j-066" } }, "reply_to": null, "ends_turn": true, "text": "" }),
            ],
        ),
        ("network_accounts", vec![json!({ "cursor": null })]),
        ("network_account", vec![json!({ "number": 21 })]),
        (
            "network_schema",
            vec![
                json!({}),
                json!({ "program": "forge" }),
                json!({ "program": "chat", "op": "post_message", "query": null, "whole": null }),
                json!({ "program": "forge", "query": "log" }),
                json!({ "program": "files", "whole": true }),
            ],
        ),
        (
            "network_query",
            vec![
                json!({ "program": "board", "query": { "jobs": { "page": { "limit": 1 } } } }),
                json!({ "program": "files", "query": "head" }),
                json!({ "program": "forge", "query": { "tree": {
                "repo": "programs", "at": COMMIT, "path": { "utf8": "crates/it's" }, "page": { "after": null, "limit": null },
            } } }),
                json!({ "program": "chat", "query": { "search": { "text": PROSE, "channel": null } } }),
                json!({ "program": "forge", "query": { "log": {
                    "repo": "programs",
                    "from": { "ref": { "utf8": "refs/heads/j-066/it's" } },
                    "exclude": { "oid": COMMIT },
                    "page": { "after": null, "limit": 1 },
                } } }),
            ],
        ),
        (
            "network_encode",
            vec![
                json!({ "program": "forge", "op": { "change_close": { "repo": "tech-wake", "n": 999999 } } }),
                json!({ "program": "forge", "payload": "00" }),
            ],
        ),
        (
            "network_call",
            vec![
                json!({ "program": "forge", "op": { "change_close": { "repo": "tech-wake", "n": 1 } }, "ends_turn": true }),
                json!({ "program": "forge", "op": { "change_close": { "repo": "tech-wake", "n": 999999 } } }),
                json!({ "program": "egress", "op": { "request": {
                "request": { "http": {
                    "service": "pods",
                    "head": { "method": "post", "target": "/v1/pods", "headers": [["content-type", "application/json"]] },
                    "body": [{ "sha256": SNAPSHOT }],
                } },
                "delivery": "whole",
                "wait": null,
            } } }),
                json!({ "program": "chat", "op": { "post_message": { "channel_id": "j-066", "text": PROSE, "reply_to": null } } }),
                json!({ "program": "harness", "op": { "book": { "height": 1, "target": "forge", "payload": [], "thread": null } } }),
                json!({ "program": "forge", "op": { "change_open": {
                    "repo": "programs",
                    "from": { "ref": { "utf8": "refs/heads/j-066/utf8" } },
                    "into": { "utf8": "refs/heads/dev" },
                    "title": "nested \"utf8\" bytes",
                    "body": PROSE,
                    "reviewers": [{ "account": 17 }],
                } } }),
            ],
        ),
        (
            "blob_put",
            vec![
                json!({ "kind": "part", "content": "{\"command\":[\"sh\",\"-c\",\"echo 'hi' \\\"there\\\"\"]}" }),
                json!({ "kind": "chunk", "source": "/home/tech/work/j-066/now.sh", "snapshot": SNAPSHOT, "hash": "sha1" }),
            ],
        ),
        (
            "thread_search",
            vec![json!({ "pattern": "\"op\": \"{\\\"Repo\\\"", "frame": 3, "around": 80 })],
        ),
        (
            "thread_read",
            vec![json!({ "frame": 1, "offset": 0, "length": null })],
        ),
        (
            "thread_topic",
            vec![
                json!({ "topic": "J-066: it's \"streamed\" – 🦆", "ends_turn": true }),
                json!({ "topic": "J-066", "ends_turn": false }),
            ],
        ),
        (
            "open_work",
            vec![
                json!({ "channel": "j-111", "handoff": PROSE }),
                json!({ "resource": { "program": "ducktape-industries/pages", "kind": "page", "id": "17" }, "root": 4, "handoff": PROSE }),
            ],
        ),
        (
            "schedule_run",
            vec![
                json!({ "height": 106505, "program": "forge", "op": { "change_close": { "repo": "tech-wake", "n": 999999 } } }),
                json!({ "blocks": 60, "program": "forge", "op": { "change_close": { "repo": "tech-wake", "n": 999999 } } }),
                json!({ "height": 1, "program": "files", "op": { "commit": {
                "base": null, "message": PROSE, "changes": [{ "remove": { "path": "/x" } }],
            } } }),
            ],
        ),
        ("schedule_list", vec![json!({}), json!({ "cursor": null })]),
        ("schedule_cancel", vec![json!({ "entry": 82013 })]),
    ]
}
