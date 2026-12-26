//! One conversation that moved between Claude and Codex, replayed to each in both directions:
//! what each block becomes depends on who wrote it and who reads the call, by the lane rule's
//! table, with nothing a reader can't take ever sent to it.
use model_wire::{
    Block, Lane, Message, Request, Shown, Target, Thinking, Tool, UserBlock, anthropic, codex, fit,
};
use serde_json::{Value, json};

const CLAUDE: &str = "claude-opus-5-5";
const GPT: &str = "gpt-6.1-sol";

fn lane(provider: &str, model: &str, service: &str, account: &str) -> Lane {
    Lane {
        service: Some(service.into()),
        account: Some(account.into()),
        ..Lane::of(provider, model)
    }
}

fn result(call: &str) -> UserBlock {
    UserBlock::Result {
        call: call.into(),
        failed: false,
        content: vec![Shown::Text {
            text: format!("read {call}"),
        }],
    }
}

fn reasoning_item() -> Value {
    json!({ "type": "reasoning", "id": "rs_1", "encrypted_content": "gAAAA-codex-sealed", "summary": [{ "type": "summary_text", "text": "codex plans" }] })
}

fn conversation() -> Vec<Message> {
    let searched = json!({
        "type": "web_search_tool_result", "tool_use_id": "srvtoolu_1",
        "content": [{ "type": "web_search_result", "title": "Ducktape", "url": "https://ducktape.example", "encrypted_content": "Eq-search-sealed" }],
    });
    let cited = json!({ "type": "web_search_result_location", "title": "Ducktape", "url": "https://ducktape.example", "encrypted_index": "Eo-index-sealed" });
    vec![
        Message::User {
            blocks: vec![UserBlock::Text {
                text: "look it up, then read both files".into(),
            }],
        },
        Message::Assistant {
            lane: lane(anthropic::PROVIDER, CLAUDE, "models", "claude-a"),
            blocks: vec![
                Block::Reasoning {
                    text: "claude thinks".into(),
                    sealed: Some("claude-signature".into()),
                },
                Block::Redacted {
                    sealed: "claude-redacted".into(),
                },
                Block::ServerToolUse {
                    id: "srvtoolu_1".into(),
                    name: "web_search".into(),
                    input: r#"{"query":"ducktape"}"#.into(),
                },
                Block::ServerToolResult {
                    sealed: searched.to_string(),
                },
                Block::Text {
                    text: "Ducktape is a network.".into(),
                    citations: vec![cited.to_string()],
                },
                Block::ToolUse {
                    id: "toolu_1".into(),
                    name: "files_read".into(),
                    input: r#"{"path":"/a"}"#.into(),
                },
            ],
        },
        Message::User {
            blocks: vec![result("toolu_1")],
        },
        Message::Assistant {
            lane: lane(codex::PROVIDER, GPT, "zk-codex", "codex-a"),
            blocks: vec![
                Block::Reasoning {
                    text: "codex plans".into(),
                    sealed: Some(reasoning_item().to_string()),
                },
                Block::ToolUse {
                    id: "call_1".into(),
                    name: "files_read".into(),
                    input: r#"{"path":"/b"}"#.into(),
                },
                Block::ToolUse {
                    id: "call|2".into(),
                    name: "files_read".into(),
                    input: r#"{"path":"/c"}"#.into(),
                },
            ],
        },
        Message::User {
            blocks: vec![result("call_1"), result("call|2")],
        },
    ]
}

fn request(model: &str, target: Target) -> Request {
    Request {
        model: model.into(),
        max_tokens: 4096,
        thinking: Some(Thinking::High),
        messages: conversation(),
        target,
        ..Request::default()
    }
}

fn pinned(service: &str, account: &str) -> Target {
    Target::Pinned {
        service: service.into(),
        account: account.into(),
    }
}

fn preferred(service: &str, account: &str) -> Target {
    Target::Preferred {
        service: service.into(),
        account: account.into(),
    }
}

fn kinds(message: &Message) -> Vec<String> {
    let Message::Assistant { blocks, .. } = message else {
        return Vec::new();
    };
    let kind = |block: &Block| {
        let kind = match block {
            Block::Text { citations, .. } if citations.is_empty() => "text",
            Block::Text { .. } => "cited",
            Block::Reasoning { .. } => "reasoning",
            Block::Redacted { .. } => "redacted",
            Block::ToolUse { .. } => "tool_use",
            Block::ServerToolUse { .. } => "server_tool_use",
            Block::ServerToolResult { .. } => "server_tool_result",
            Block::Summary { .. } => "summary",
            Block::Image { .. } => "image",
            Block::Kept { .. } => "kept",
            Block::Undrawn { .. } => "undrawn",
            Block::Unknown => "unknown",
        };
        kind.to_owned()
    };
    blocks.iter().map(kind).collect()
}

fn shown(request: &Request) -> (Vec<String>, Vec<String>) {
    (kinds(&request.messages[1]), kinds(&request.messages[3]))
}

#[test]
fn claude_on_its_own_account_reads_its_own_blocks_whole_and_codexs_tool_calls_only() {
    let fitted = fit::fit(
        &request(CLAUDE, pinned("models", "claude-a")),
        anthropic::PROVIDER,
    );
    let claude = [
        "reasoning",
        "redacted",
        "server_tool_use",
        "server_tool_result",
        "cited",
        "tool_use",
    ];
    assert_eq!(
        shown(&fitted),
        (
            claude.map(String::from).to_vec(),
            vec!["tool_use".into(); 2]
        )
    );
    let body = anthropic::body(
        &request(CLAUDE, pinned("models", "claude-a")),
        anthropic::Ask::Turn,
    );
    let text = body.to_string();
    for sealed in [
        "claude-signature",
        "claude-redacted",
        "Eq-search-sealed",
        "Eo-index-sealed",
    ] {
        assert!(
            text.contains(sealed),
            "{sealed} goes back to its own account"
        );
    }
    for codex in ["gAAAA-codex-sealed", "codex plans"] {
        assert!(!text.contains(codex), "{codex} never reaches Claude");
    }
}

#[test]
fn claude_on_another_account_keeps_its_thinking_and_reads_the_search_as_words() {
    let fitted = fit::fit(
        &request(CLAUDE, pinned("models", "claude-b")),
        anthropic::PROVIDER,
    );
    let claude = ["reasoning", "redacted", "text", "text", "text", "tool_use"];
    assert_eq!(shown(&fitted).0, claude.map(String::from).to_vec());
    let body = anthropic::body(
        &request(CLAUDE, pinned("models", "claude-b")),
        anthropic::Ask::Turn,
    );
    let text = body.to_string();
    assert!(
        text.contains("claude-signature"),
        "a signature reads on any account of its model"
    );
    for sealed in ["Eq-search-sealed", "Eo-index-sealed"] {
        assert!(
            !text.contains(sealed),
            "{sealed} reads only on its own account"
        );
    }
    assert!(
        text.contains("https://ducktape.example"),
        "the search's pages go as words"
    );
    let unpinned = fit::fit(&request(CLAUDE, Target::Unpinned), anthropic::PROVIDER);
    assert_eq!(shown(&unpinned).0, claude.map(String::from).to_vec());
}

#[test]
fn another_claude_model_reads_no_thinking_and_codex_ids_fit_anthropics_pattern() {
    let fitted = fit::fit(
        &request("claude-sonnet-5", pinned("models", "claude-a")),
        anthropic::PROVIDER,
    );
    let claude = ["server_tool_use", "server_tool_result", "cited", "tool_use"];
    assert_eq!(shown(&fitted).0, claude.map(String::from).to_vec());
    let Message::Assistant { blocks, .. } = &fitted.messages[3] else {
        panic!("codex's turn");
    };
    let ids: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::ToolUse { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["call_1", "call_7c2"]);
    let Message::User { blocks } = &fitted.messages[4] else {
        panic!("the results");
    };
    let calls: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            UserBlock::Result { call, .. } => Some(call.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(calls, ids, "a result keeps pairing with its call");
}

#[test]
fn codex_on_its_own_account_reads_its_reasoning_and_claudes_turn_as_words_and_calls() {
    let asked = request(GPT, pinned("zk-codex", "codex-a"));
    let fitted = fit::fit(&asked, codex::PROVIDER);
    let claude = ["text", "text", "text", "tool_use"];
    let gpt = ["reasoning", "tool_use", "tool_use"];
    assert_eq!(
        shown(&fitted),
        (
            claude.map(String::from).to_vec(),
            gpt.map(String::from).to_vec()
        )
    );
    let body = codex::body(&asked);
    let text = body.to_string();
    assert!(
        text.contains("gAAAA-codex-sealed"),
        "its own reasoning goes back sealed"
    );
    let replayed = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| *item == reasoning_item());
    assert!(replayed, "{body}");
    for claude in [
        "claude-signature",
        "claude-redacted",
        "claude thinks",
        "Eq-search-sealed",
        "Eo-index-sealed",
    ] {
        assert!(!text.contains(claude), "{claude} never reaches Codex");
    }
    assert!(text.contains("Ducktape is a network."));
    let calls: Vec<&str> = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["type"] == "function_call")
        .filter_map(|item| item["call_id"].as_str())
        .collect();
    assert_eq!(calls, ["toolu_1", "call_1", "call|2"]);
}

#[test]
fn codex_on_another_account_or_unpinned_reads_no_encrypted_reasoning() {
    for target in [pinned("zk-codex", "codex-b"), Target::Unpinned] {
        let asked = request(GPT, target);
        let fitted = fit::fit(&asked, codex::PROVIDER);
        assert_eq!(shown(&fitted).1, ["tool_use", "tool_use"]);
        let text = codex::body(&asked).to_string();
        assert!(!text.contains("gAAAA-codex-sealed"), "{text}");
        assert!(!text.contains("codex plans"), "{text}");
    }
}

#[test]
fn a_harness_that_names_no_target_keeps_what_it_judged_and_no_account_scoped_reasoning() {
    let fitted = fit::fit(&request(CLAUDE, Target::Unnamed), anthropic::PROVIDER);
    let claude = [
        "reasoning",
        "redacted",
        "server_tool_use",
        "server_tool_result",
        "cited",
        "tool_use",
    ];
    assert_eq!(shown(&fitted).0, claude.map(String::from).to_vec());
    let asked = request(GPT, Target::Unnamed);
    assert_eq!(
        shown(&fit::fit(&asked, codex::PROVIDER)).1,
        ["tool_use", "tool_use"]
    );
    let text = codex::body(&asked).to_string();
    assert!(
        !text.contains("gAAAA-codex-sealed"),
        "no harness judged its account: {text}"
    );
}

#[test]
fn a_preferred_account_reads_exactly_what_a_pin_to_it_reads() {
    for (model, provider, service, account) in [
        (CLAUDE, anthropic::PROVIDER, "models", "claude-a"),
        (CLAUDE, anthropic::PROVIDER, "models", "claude-b"),
        (GPT, codex::PROVIDER, "zk-codex", "codex-a"),
        (GPT, codex::PROVIDER, "zk-codex", "codex-b"),
    ] {
        let as_pinned = fit::fit(&request(model, pinned(service, account)), provider);
        let as_preferred = fit::fit(&request(model, preferred(service, account)), provider);
        assert_eq!(as_preferred.messages, as_pinned.messages, "{account}");
    }
}

#[test]
fn codex_preferred_on_its_own_account_replays_its_reasoning_and_refitted_unpinned_drops_it() {
    let asked = request(GPT, preferred("zk-codex", "codex-a"));
    let body = codex::body(&asked);
    let replayed = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| *item == reasoning_item());
    assert!(replayed, "{body}");
    let refitted = Request {
        target: Target::Unpinned,
        ..asked
    };
    let text = codex::body(&refitted).to_string();
    assert!(!text.contains("gAAAA-codex-sealed"), "{text}");
}

#[test]
fn claude_preferred_on_its_own_account_keeps_its_search_and_refitted_unpinned_sends_words() {
    let asked = request(CLAUDE, preferred("models", "claude-a"));
    let text = anthropic::body(&asked, anthropic::Ask::Turn).to_string();
    for sealed in ["Eq-search-sealed", "Eo-index-sealed"] {
        assert!(
            text.contains(sealed),
            "{sealed} goes back to its own account"
        );
    }
    let refitted = Request {
        target: Target::Unpinned,
        ..asked
    };
    let text = anthropic::body(&refitted, anthropic::Ask::Turn).to_string();
    for sealed in ["Eq-search-sealed", "Eo-index-sealed"] {
        assert!(
            !text.contains(sealed),
            "{sealed} reads only on its own account"
        );
    }
    assert!(text.contains("https://ducktape.example"), "{text}");
}

fn summarized(lane: Lane, target: Target) -> Request {
    let sealed = r#"{"type":"compaction","content":"so far","signature":"claude-compacted"}"#;
    Request {
        model: CLAUDE.into(),
        max_tokens: 4096,
        messages: vec![
            Message::Assistant {
                lane,
                blocks: vec![Block::Summary {
                    text: "so far".into(),
                    sealed: Some(sealed.into()),
                }],
            },
            Message::User {
                blocks: vec![UserBlock::Text {
                    text: "go on".into(),
                }],
            },
        ],
        target,
        ..Request::default()
    }
}

#[test]
fn a_summarys_seal_goes_back_only_to_the_model_and_account_that_wrote_it() {
    let sent = |lane: Lane, target: Target| {
        anthropic::body(&summarized(lane, target), anthropic::Ask::Turn).to_string()
    };
    let own = lane(anthropic::PROVIDER, CLAUDE, "models", "claude-a");
    let text = sent(own.clone(), pinned("models", "claude-a"));
    assert!(text.contains("claude-compacted"), "{text}");
    let elsewhere = [
        (own.clone(), pinned("models", "claude-b")),
        (own.clone(), preferred("other", "claude-a")),
        (own.clone(), Target::Unpinned),
        (
            lane(anthropic::PROVIDER, "claude-older", "models", "claude-a"),
            pinned("models", "claude-a"),
        ),
        (
            Lane::of(anthropic::PROVIDER, CLAUDE),
            pinned("models", "claude-a"),
        ),
    ];
    for (lane, target) in elsewhere {
        let text = sent(lane, target);
        assert!(!text.contains("claude-compacted"), "{text}");
        assert!(text.contains("so far"), "{text}");
    }
}

#[test]
fn changed_tools_make_one_list_for_a_reader_that_takes_no_change_in_place() {
    let tool = |name: &str, description: &str| Tool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object" }),
    };
    let heard = |blocks: Vec<UserBlock>| Message::User { blocks };
    let hi = UserBlock::Text { text: "hi".into() };
    let changed = |defined: Vec<Tool>, withdrawn: &[&str]| UserBlock::Tools {
        defined,
        withdrawn: withdrawn.iter().map(|name| (*name).to_owned()).collect(),
    };
    let first = changed(
        vec![tool("read", "Read it whole."), tool("say", "Say.")],
        &["list"],
    );
    let second = changed(vec![tool("list", "List again.")], &["say"]);
    let asked = |model: &str| Request {
        model: model.into(),
        tools: vec![tool("list", "List."), tool("read", "Read.")],
        messages: vec![
            heard(vec![hi.clone(), first.clone()]),
            heard(vec![second.clone()]),
        ],
        ..Request::default()
    };
    let (claude, gpt) = (asked(CLAUDE), asked(GPT));
    assert_eq!(fit::fit(&claude, anthropic::PROVIDER), claude);
    let older = asked("claude-sonnet-4-5");
    for (asked, provider) in [(gpt, codex::PROVIDER), (older, anthropic::PROVIDER)] {
        let fitted = fit::fit(&asked, provider);
        let made = [tool("read", "Read it whole."), tool("list", "List again.")];
        assert_eq!(fitted.tools, made, "{provider}");
        assert_eq!(
            fitted.messages,
            [heard(vec![hi.clone()]), heard(Vec::new())]
        );
        assert_eq!(fit::fit(&fitted, provider), fitted);
    }
}

fn claude_named(account: Option<&str>) -> Lane {
    match account {
        Some(account) => lane(anthropic::PROVIDER, CLAUDE, "models", account),
        None => Lane::of(anthropic::PROVIDER, CLAUDE),
    }
}

fn search_deferred_behind_a_call(asker: Option<&str>) -> Vec<Message> {
    vec![
        Message::User {
            blocks: vec![UserBlock::Text {
                text: "look it up and read the file".into(),
            }],
        },
        Message::Assistant {
            lane: claude_named(asker),
            blocks: vec![
                Block::ServerToolUse {
                    id: "srvtoolu_1".into(),
                    name: "web_search".into(),
                    input: r#"{"query":"ducktape"}"#.into(),
                },
                Block::ToolUse {
                    id: "toolu_1".into(),
                    name: "files_read".into(),
                    input: r#"{"path":"/a"}"#.into(),
                },
            ],
        },
        Message::User {
            blocks: vec![result("toolu_1")],
        },
    ]
}

fn searched_a_turn_later(asker: Option<&str>, answerer: Option<&str>) -> Vec<Message> {
    let searched = json!({
        "type": "web_search_tool_result", "tool_use_id": "srvtoolu_1",
        "content": [{ "type": "web_search_result", "title": "Ducktape", "url": "https://ducktape.example", "encrypted_content": "Eq-search-sealed" }],
    });
    let mut messages = search_deferred_behind_a_call(asker);
    messages.push(Message::Assistant {
        lane: claude_named(answerer),
        blocks: vec![
            Block::ServerToolResult {
                sealed: searched.to_string(),
            },
            Block::Text {
                text: "Ducktape is a network.".into(),
                citations: Vec::new(),
            },
        ],
    });
    messages.push(Message::User {
        blocks: vec![UserBlock::Text {
            text: "go on".into(),
        }],
    });
    messages
}

fn turns_sent_to_claude_a(messages: Vec<Message>) -> Vec<Vec<String>> {
    let asked = Request {
        messages,
        ..request(CLAUDE, pinned("models", "claude-a"))
    };
    let fitted = fit::fit(&asked, anthropic::PROVIDER);
    let assistant = |message: &&Message| matches!(message, Message::Assistant { .. });
    fitted
        .messages
        .iter()
        .filter(assistant)
        .map(kinds)
        .collect()
}

#[test]
fn a_search_answered_a_turn_later_goes_back_sealed_only_where_its_result_does() {
    let own = Some("claude-a");
    assert_eq!(
        turns_sent_to_claude_a(searched_a_turn_later(own, own)),
        [
            vec!["server_tool_use", "tool_use"],
            vec!["server_tool_result", "text"]
        ]
    );
    for (asker, answerer) in [
        (own, None),
        (own, Some("claude-b")),
        (None, own),
        (Some("claude-b"), own),
    ] {
        assert_eq!(
            turns_sent_to_claude_a(searched_a_turn_later(asker, answerer)),
            [vec!["text", "tool_use"], vec!["text", "text"]],
            "asked by {asker:?}, answered by {answerer:?}"
        );
    }
}

#[test]
fn a_search_still_deferred_goes_back_sealed_to_its_account_and_to_no_other_at_all() {
    assert_eq!(
        turns_sent_to_claude_a(search_deferred_behind_a_call(Some("claude-a"))),
        [vec!["server_tool_use", "tool_use"]]
    );
    for asker in [None, Some("claude-b")] {
        assert_eq!(
            turns_sent_to_claude_a(search_deferred_behind_a_call(asker)),
            [vec!["tool_use"]],
            "asked by {asker:?}"
        );
    }
}

fn types_sent_to_anthropic(messages: Vec<Message>, account: &str) -> Vec<(String, Vec<String>)> {
    let asked = Request {
        messages,
        ..request(CLAUDE, pinned("models", account))
    };
    let body = anthropic::body(&asked, anthropic::Ask::Turn);
    let types = |message: &Value| {
        let blocks = message["content"].as_array().unwrap().iter();
        blocks
            .map(|block| block["type"].as_str().unwrap().to_owned())
            .collect()
    };
    let messages = body["messages"].as_array().unwrap().iter();
    messages
        .map(|message| (message["role"].as_str().unwrap().to_owned(), types(message)))
        .collect()
}

fn sent(role: &str, types: &[&str]) -> (String, Vec<String>) {
    let types = types.iter().map(|kind| (*kind).to_owned());
    (role.to_owned(), types.collect())
}

fn search(id: &str) -> Block {
    Block::ServerToolUse {
        id: id.into(),
        name: "web_search".into(),
        input: r#"{"query":"ducktape"}"#.into(),
    }
}

fn found(id: &str) -> Block {
    let result = json!({ "type": "web_search_tool_result", "tool_use_id": id, "content": [] });
    Block::ServerToolResult {
        sealed: result.to_string(),
    }
}

fn thought() -> Block {
    Block::Reasoning {
        text: String::new(),
        sealed: Some("claude-signature".into()),
    }
}

fn said_by_claude_a(blocks: Vec<Block>) -> Vec<Message> {
    vec![
        Message::User {
            blocks: vec![UserBlock::Text {
                text: "look it up".into(),
            }],
        },
        Message::Assistant {
            lane: claude_named(Some("claude-a")),
            blocks,
        },
    ]
}

#[test]
fn a_turn_whose_search_waits_behind_its_calls_ends_in_its_calls_for_another_account() {
    let call = |id: &str| Block::ToolUse {
        id: id.into(),
        name: "files_read".into(),
        input: "{}".into(),
    };
    let calls = [call("toolu_1"), call("toolu_2")];
    let mut messages =
        said_by_claude_a([vec![thought()], calls.into(), vec![search("s1")]].concat());
    messages.push(Message::User {
        blocks: vec![result("toolu_1"), result("toolu_2")],
    });
    let asked = sent("user", &["text"]);
    let answered = sent("user", &["tool_result", "tool_result"]);
    assert_eq!(
        types_sent_to_anthropic(messages.clone(), "claude-a"),
        [
            asked.clone(),
            sent(
                "assistant",
                &["thinking", "tool_use", "tool_use", "server_tool_use"]
            ),
            answered.clone(),
        ]
    );
    assert_eq!(
        types_sent_to_anthropic(messages, "claude-b"),
        [
            asked,
            sent("assistant", &["thinking", "tool_use", "tool_use"]),
            answered,
        ],
        "words after the calls read as a prefill, which the API refuses"
    );
}

#[test]
fn a_turn_paused_at_its_search_is_asked_afresh_or_asked_to_go_on_by_another_account() {
    let asked = sent("user", &["text"]);
    let only_searching = said_by_claude_a(vec![thought(), search("s1")]);
    assert_eq!(
        types_sent_to_anthropic(only_searching.clone(), "claude-a"),
        [
            asked.clone(),
            sent("assistant", &["thinking", "server_tool_use"])
        ]
    );
    assert_eq!(
        types_sent_to_anthropic(only_searching, "claude-b"),
        std::slice::from_ref(&asked)
    );
    let first = [thought(), search("s1"), found("s1"), thought()];
    for rest in [vec![], vec![search("s2")]] {
        let paused = said_by_claude_a([first.to_vec(), rest].concat());
        assert_eq!(
            types_sent_to_anthropic(paused, "claude-b"),
            [
                asked.clone(),
                sent("assistant", &["thinking", "text", "text"]),
                asked.clone(),
            ],
            "a request that ends in the model's own turn is refused"
        );
    }
}
