//! The lane rule over two real adapters: one conversation that moved between Claude and Codex, replayed to
//! each in both directions. What each block becomes depends on who wrote it and who reads the call, and
//! nothing a reader can't take is ever sent to it.
use anthropic_messages as anthropic;
use model_adapter_anthropic::ModelAdapterAnthropic as Anthropic;
use model_adapter_openai::ModelAdapterOpenai as OpenAi;
use model_adapter_trait::fit::{Plains, Reader, fit, unread};
use model_adapter_trait::{Account, Adapter, Ask, Plain, Said};
use model_wire::{Block, Lane, Message, Request, Shown, Target, Thinking, UserBlock};
use openai_responses as openai;
use serde_json::{Value, json};

const CLAUDE: &str = "claude-opus-5-5";
const GPT: &str = "gpt-6.1-sol";

fn plainly(provider: &str, block: &[u8]) -> Plain {
    let block: Block = serde_json::from_slice(block).unwrap();
    match provider {
        anthropic::PROVIDER => Anthropic.plain(&block),
        openai::PROVIDER => OpenAi.plain(&block),
        other => panic!("no adapter of {other} is asked here"),
    }
}

fn fitted(request: &Request, provider: &str) -> Request {
    let seals = match provider {
        anthropic::PROVIDER => Anthropic.about().seals,
        _ => OpenAi.about().seals,
    };
    let plains: Plains = unread(request)
        .iter()
        .flat_map(|(writer, blocks)| {
            let said = blocks.iter();
            said.map(|(place, block)| (*place, plainly(writer, block)))
        })
        .collect();
    fit(request, Reader { provider, seals }, &plains)
}

fn sent_by(adapter: impl Adapter, request: &Request, provider: &str) -> Value {
    let account = Account {
        base: "https://api.example.org".into(),
        signed_in: false,
    };
    let Ok(Said::Call(call)) = adapter.write(Ask::Turn, account, fitted(request, provider)) else {
        panic!("a turn is a call");
    };
    serde_json::from_slice(&call.body).unwrap()
}

fn to_claude(request: &Request) -> Value {
    sent_by(Anthropic, request, anthropic::PROVIDER)
}

fn to_gpt(request: &Request) -> Value {
    sent_by(OpenAi, request, openai::PROVIDER)
}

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
            lane: lane(openai::PROVIDER, GPT, "zk-codex", "codex-a"),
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
    let fits = fitted(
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
        shown(&fits),
        (
            claude.map(String::from).to_vec(),
            vec!["tool_use".into(); 2]
        )
    );
    let body = to_claude(&request(CLAUDE, pinned("models", "claude-a")));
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

fn assert_search(text: &str) {
    assert!(text.contains("Web search for: ducktape"), "{text}");
    assert!(
        text.contains("Search results:\n> Ducktape https://ducktape.example"),
        "{text}"
    );
    assert!(
        text.contains("Cited sources:\n> Ducktape https://ducktape.example"),
        "{text}"
    );
    assert!(!text.contains("Ducktape is a network."), "{text}");
    assert!(!text.contains("[web_"), "{text}");
}

#[test]
fn an_unnamed_search_stays_out_of_the_reply_and_precedes_the_next_question() {
    let mut asked = request(CLAUDE, Target::Unpinned);
    asked.messages.truncate(3);
    let Message::Assistant { lane, blocks } = &mut asked.messages[1] else {
        panic!()
    };
    *lane = claude_named(None);
    blocks.pop();
    let question = UserBlock::Text {
        text: "Which page?".into(),
    };
    asked.messages[2] = Message::User {
        blocks: vec![question.clone()],
    };
    let fits = fitted(&asked, anthropic::PROVIDER);
    assert_eq!(kinds(&fits.messages[1]), ["reasoning", "redacted", "text"]);
    let Message::User { blocks } = &fits.messages[2] else {
        panic!()
    };
    let [UserBlock::Text { text }, original] = &blocks[..] else {
        panic!()
    };
    assert_search(text);
    assert_eq!(original, &question);
    let reader = Reader {
        provider: openai::PROVIDER,
        seals: OpenAi.about().seals,
    };
    let missing = fit(&asked, reader, &Plains::new());
    let Message::Assistant { blocks, .. } = &missing.messages[1] else {
        panic!()
    };
    assert_eq!(
        blocks,
        &[Block::Text {
            text: "Ducktape is a network.".into(),
            citations: vec![]
        }]
    );
    assert_eq!(missing.messages[2], asked.messages[2]);
}

#[test]
fn claude_on_another_account_keeps_its_thinking_and_reads_the_search_as_words() {
    let fits = fitted(
        &request(CLAUDE, pinned("models", "claude-b")),
        anthropic::PROVIDER,
    );
    let claude = ["reasoning", "redacted", "text", "tool_use"];
    assert_eq!(shown(&fits).0, claude.map(String::from).to_vec());
    let body = to_claude(&request(CLAUDE, pinned("models", "claude-b")));
    let assistant = &body["messages"][1]["content"];
    assert_eq!(
        assistant[2],
        json!({"type":"text", "text":"Ducktape is a network."})
    );
    assert_eq!(assistant[3]["id"], "toolu_1");
    let after = &body["messages"][2];
    assert_eq!(after["role"], "user");
    assert_eq!(after["content"][0]["tool_use_id"], "toolu_1");
    assert_search(after["content"][1]["text"].as_str().unwrap());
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
    let unpinned = fitted(&request(CLAUDE, Target::Unpinned), anthropic::PROVIDER);
    assert_eq!(shown(&unpinned).0, claude.map(String::from).to_vec());
}

#[test]
fn another_claude_model_reads_no_thinking_and_codex_ids_fit_anthropics_pattern() {
    let fits = fitted(
        &request("claude-sonnet-5", pinned("models", "claude-a")),
        anthropic::PROVIDER,
    );
    let claude = ["server_tool_use", "server_tool_result", "cited", "tool_use"];
    assert_eq!(shown(&fits).0, claude.map(String::from).to_vec());
    let body = to_claude(&request("claude-sonnet-5", pinned("models", "claude-a")));
    let named = |place: usize, kind: &str, key: &str| -> Vec<String> {
        let blocks = body["messages"][place]["content"].as_array().unwrap();
        let of_it = blocks.iter().filter(|block| block["type"] == kind);
        of_it
            .filter_map(|block| block[key].as_str().map(str::to_owned))
            .collect()
    };
    let ids = named(3, "tool_use", "id");
    assert_eq!(ids, ["call_1", "call_7c2"]);
    let calls = named(4, "tool_result", "tool_use_id");
    assert_eq!(calls, ids, "a result keeps pairing with its call");
}

#[test]
fn codex_on_its_own_account_reads_its_reasoning_and_claudes_turn_as_words_and_calls() {
    let asked = request(GPT, pinned("zk-codex", "codex-a"));
    let fits = fitted(&asked, openai::PROVIDER);
    let claude = ["text", "tool_use"];
    let gpt = ["reasoning", "tool_use", "tool_use"];
    assert_eq!(
        shown(&fits),
        (
            claude.map(String::from).to_vec(),
            gpt.map(String::from).to_vec()
        )
    );
    let body = to_gpt(&asked);
    let input = &body["input"];
    assert_eq!(input[1]["role"], "assistant");
    assert_eq!(input[1]["content"][0]["text"], "Ducktape is a network.");
    assert_eq!(input[2]["type"], "function_call");
    assert_eq!(input[3]["type"], "function_call_output");
    assert_eq!(input[4]["role"], "user");
    assert_search(input[4]["content"][0]["text"].as_str().unwrap());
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
        let fits = fitted(&asked, openai::PROVIDER);
        assert_eq!(shown(&fits).1, ["tool_use", "tool_use"]);
        let text = to_gpt(&asked).to_string();
        assert!(!text.contains("gAAAA-codex-sealed"), "{text}");
        assert!(!text.contains("codex plans"), "{text}");
    }
}

#[test]
fn codex_pinned_to_its_own_account_replays_its_reasoning_and_refitted_unpinned_drops_it() {
    let asked = request(GPT, pinned("zk-codex", "codex-a"));
    let body = to_gpt(&asked);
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
    let text = to_gpt(&refitted).to_string();
    assert!(!text.contains("gAAAA-codex-sealed"), "{text}");
}

#[test]
fn claude_pinned_to_its_own_account_keeps_its_search_and_refitted_unpinned_sends_words() {
    let asked = request(CLAUDE, pinned("models", "claude-a"));
    let text = to_claude(&asked).to_string();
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
    let text = to_claude(&refitted).to_string();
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
    let sent = |lane: Lane, target: Target| to_claude(&summarized(lane, target)).to_string();
    let own = lane(anthropic::PROVIDER, CLAUDE, "models", "claude-a");
    let text = sent(own.clone(), pinned("models", "claude-a"));
    assert!(text.contains("claude-compacted"), "{text}");
    let elsewhere = [
        (own.clone(), pinned("models", "claude-b")),
        (own.clone(), pinned("other", "claude-a")),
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
    let fits = fitted(&asked, anthropic::PROVIDER);
    let assistant = |message: &&Message| matches!(message, Message::Assistant { .. });
    fits.messages.iter().filter(assistant).map(kinds).collect()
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
            [vec!["tool_use"], vec!["text"]],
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
    let body = to_claude(&asked);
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
        let body = to_claude(&Request {
            messages: paused,
            ..request(CLAUDE, pinned("models", "claude-b"))
        });
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1, "no assistant speech: {messages:?}");
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[0]["content"][0]["text"], "look it up");
        let evidence = messages[0]["content"][1]["text"].as_str().unwrap();
        assert_eq!(evidence.matches("Web search for:").count(), 1);
        assert!(evidence.contains("No results."));
    }
}

#[test]
fn a_paused_reply_keeps_its_words_and_the_continuation_gets_its_sources() {
    let mut asked = request(CLAUDE, pinned("models", "claude-b"));
    asked.messages.truncate(2);
    let Message::Assistant { blocks, .. } = &mut asked.messages[1] else {
        panic!()
    };
    blocks.pop();
    blocks.push(thought());
    let body = to_claude(&asked);
    let messages = &body["messages"];
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"].as_array().unwrap().len(), 3);
    assert_eq!(messages[1]["content"][2]["text"], "Ducktape is a network.");
    assert_eq!(messages[2]["role"], "user");
    assert_search(messages[2]["content"][0]["text"].as_str().unwrap());
    assert!(
        messages[2]["content"][1]["text"]
            .as_str()
            .unwrap()
            .contains("Go on")
    );
}

#[test]
fn earlier_searches_wait_for_the_result_even_beside_a_native_deferral() {
    let mut messages = said_by_claude_a(vec![search("s1"), found("s1")]);
    messages.push(Message::Assistant {
        lane: claude_named(None),
        blocks: vec![search("s2"), found("s2")],
    });
    messages.extend(
        search_deferred_behind_a_call(Some("claude-b"))
            .into_iter()
            .skip(1),
    );
    let asked = Request {
        messages,
        ..request(CLAUDE, pinned("models", "claude-b"))
    };
    let body = to_claude(&asked);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["content"][0]["type"], "server_tool_use");
    assert_eq!(messages[1]["content"][1]["id"], "toolu_1");
    assert_eq!(messages[2]["role"], "user");
    let answer = messages[2]["content"].as_array().unwrap();
    assert_eq!(answer.len(), 1, "only tool results are allowed");
    assert_eq!(answer[0]["tool_use_id"], "toolu_1");
    assert_eq!(answer[0]["content"][0]["text"], "read toolu_1");
    let quoted = answer[0]["content"][1]["text"].as_str().unwrap();
    assert_eq!(quoted.matches("Web search for:").count(), 2);
}

#[test]
fn earlier_results_do_not_end_a_native_pause() {
    let mut messages = said_by_claude_a(vec![search("s1"), found("s1")]);
    messages.push(Message::Assistant {
        lane: claude_named(Some("claude-b")),
        blocks: vec![search("s2")],
    });
    let asked = Request {
        messages,
        ..request(CLAUDE, pinned("models", "claude-b"))
    };
    let body = to_claude(&asked);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.last().unwrap()["content"][0]["id"], "s2");
    assert!(messages.iter().any(|message| message["role"] == "user" && message.to_string().contains("No results.")));
}
