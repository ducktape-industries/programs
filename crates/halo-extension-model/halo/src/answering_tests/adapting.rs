//! What a call asks the programs that call its providers, over a node that runs them: who writes it, who
//! gives the words of what another sealed, how often one is asked with a line of an answer, and what is
//! read of an answer that has ended. A provider no program calls has its call given back.
use model_wire::{Block, Lane, Message, Request, UserBlock};

use super::forming::{completed, message, opened, word, words};
use super::*;

const CLAUDE: &str = "https://api.anthropic.com";

fn asks_of(node: &Node) -> usize {
    let asks = node.asked.iter().filter(|asked| *asked == halo::QUERY_HERE);
    asks.count()
}

fn an_answer() -> Vec<Value> {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    says
}

fn ends_in_a_reply(node: &Node) -> bool {
    let Some(Op::Report { report, .. }) = node.landed.last() else {
        return false;
    };
    let Report::Completed { last, .. } = report else {
        return false;
    };
    let last = last.last().map(|event| event.data.clone());
    last.is_some_and(|last| String::from_utf8_lossy(&last).contains("reply"))
}

#[test]
fn a_call_of_a_provider_no_program_calls_is_given_back_with_why_and_its_account_stays() {
    let request = Request::default();
    let mut node = Node::asking("gone", "https://gone.example", model_wire::TURN, &request);
    let Report::Unsent { why, gone: false } = node.reported(&assigned()) else {
        panic!("model may hand the call on");
    };
    assert_eq!(why, "no program of this network calls gone");
    assert!(!node.asked.iter().any(|asked| asked == halo::HTTP_WHILE));
}

fn searched(provider: &str, blocks: Vec<Block>) -> Message {
    Message::Assistant {
        lane: Lane::of(provider, "another"),
        blocks,
    }
}

#[test]
fn what_another_provider_sealed_goes_as_the_words_its_own_program_gives_and_never_as_its_seal() {
    let found = |id: &str, page: &str| {
        json!({
            "type": "web_search_tool_result", "tool_use_id": id,
            "content": [{ "type": "web_search_result", "title": "A page", "url": page, "encrypted_content": "c1pher" }],
        })
    };
    let search = |id: &str| Block::ServerToolUse {
        id: id.into(),
        name: "web_search".into(),
        input: r#"{"query":"ducktape"}"#.into(),
    };
    let result = |id: &str, page: &str| Block::ServerToolResult {
        sealed: found(id, page).to_string(),
    };
    let said = |text: &str| Block::Text {
        text: text.into(),
        citations: Vec::new(),
    };
    let thought = Block::Reasoning {
        text: String::new(),
        sealed: Some("claude-signature".into()),
    };
    let asked = |text: &str| Message::User {
        blocks: vec![UserBlock::Text { text: text.into() }],
    };
    let page = "https://pages.example/found";
    let unread = "https://pages.example/unread";
    let claude = vec![thought, search("s1"), result("s1", page), said("Found it.")];
    let gone = vec![search("s2"), result("s2", unread), said("So did another.")];
    let messages = vec![
        asked("look it up"),
        searched("anthropic", claude),
        asked("again"),
        searched("gone", gone),
        asked("and then?"),
    ];
    let mut node = Node::streaming(&an_answer(), messages);
    node.runs(&assigned()).unwrap();
    let sent = String::from_utf8_lossy(&node.sent);
    for goes in [page, "Found it.", "So did another."] {
        assert!(sent.contains(goes), "{goes}: {sent}");
    }
    for stays in ["c1pher", "claude-signature", unread] {
        assert!(!sent.contains(stays), "{stays}: {sent}");
    }
    assert!(ends_in_a_reply(&node));
}

#[test]
fn a_program_that_fails_leaves_only_its_own_words_out_of_a_conversation_that_went_on_elsewhere() {
    let found = json!({
        "type": "web_search_tool_result", "tool_use_id": "s1",
        "content": [{ "type": "web_search_result", "title": "A page", "url": "https://pages.example", "encrypted_content": "c1pher" }],
    });
    let sealed = found.to_string();
    let said = Block::Text {
        text: "Found it.".into(),
        citations: Vec::new(),
    };
    let messages = vec![
        searched("anthropic", vec![Block::ServerToolResult { sealed }, said]),
        Message::User {
            blocks: vec![UserBlock::Text {
                text: "and then?".into(),
            }],
        },
    ];
    let mut node = Node::streaming(&an_answer(), messages);
    node.fails = Some(model_adapter_anthropic::PROGRAM);
    node.runs(&assigned()).unwrap();
    let sent = String::from_utf8_lossy(&node.sent);
    assert!(sent.contains("Found it."), "{sent}");
    assert!(!sent.contains("pages.example"), "{sent}");
    assert!(ends_in_a_reply(&node));
}

#[test]
fn a_program_is_asked_with_whole_lines_however_small_the_pieces_an_answer_comes_in() {
    const PIECE: usize = 7;
    let mut whole = Node::streaming_a_turn_of_openai(&an_answer());
    let said: Vec<u8> = whole
        .says
        .as_ref()
        .unwrap()
        .iter()
        .flatten()
        .copied()
        .collect();
    whole.says = Some([said.clone()].into());
    whole.runs(&assigned()).unwrap();
    assert!(ends_in_a_reply(&whole));
    let mut pieces = Node::streaming_a_turn_of_openai(&[]);
    pieces.says = Some(said.chunks(PIECE).map(<[u8]>::to_vec).collect());
    pieces.runs(&assigned()).unwrap();
    assert!(ends_in_a_reply(&pieces));
    let lines = said.iter().filter(|byte| **byte == b'\n').count();
    let more = asks_of(&pieces) - asks_of(&whole);
    assert!(
        more < lines && lines < said.len() / PIECE,
        "{more} of {lines}"
    );
}

#[test]
fn nothing_is_read_past_what_ended_an_answer() {
    let mut says = an_answer();
    says.extend([completed(&[]), completed(&[])]);
    let mut node = Node::streaming_a_turn_of_openai(&says);
    node.runs(&assigned()).unwrap();
    assert!(ends_in_a_reply(&node));
    assert_eq!(node.says.unwrap().len(), 2);
}

#[test]
fn a_summary_claude_streams_is_answered_whole_with_its_seal() {
    let request = Request {
        model: "claude-test".into(),
        max_tokens: 8,
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text { text: "Hi".into() }],
        }],
        ..Request::default()
    };
    let mut node = Node::asking("anthropic", CLAUDE, model_wire::SUMMARY, &request);
    let says = [
        json!({ "type": "message_start", "message": { "model": "m", "content": [], "usage": { "input_tokens": 9, "output_tokens": 1 } } }),
        json!({ "type": "ping" }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "compaction", "content": null } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "compaction_delta", "content": "So far." } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "compaction" }, "usage": { "output_tokens": 5 } }),
        json!({ "type": "message_stop" }),
    ];
    let lines: String = (says.iter())
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect();
    node.says = Some(lines.as_bytes().chunks(7).map(<[u8]>::to_vec).collect());
    let Report::Answer(Answer::Output(output), evidence) = node.reported(&assigned()) else {
        panic!("a summary asked whole is answered whole");
    };
    assert_eq!(evidence.outcome, Use::Completed);
    let response: halo::http::Response = abi::decode(&output).unwrap();
    assert_eq!(response.status, 200);
    let summary: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(summary["text"], "So far.");
    let sealed: Value = serde_json::from_str(summary["sealed"].as_str().unwrap()).unwrap();
    assert_eq!(
        sealed,
        json!({ "type": "compaction", "content": "So far." })
    );
}

fn summarizing(says: &[Value]) -> Node {
    let mut node = Node::streaming_a_turn_of_openai(says);
    let mut ask: Ask = abi::decode(&node.call.ask).unwrap();
    ask.head.target = model_wire::SUMMARY.into();
    ask.head
        .headers
        .push(("accept".into(), "text/event-stream".into()));
    node.call.ask = abi::encode(&ask);
    node
}

#[test]
fn a_broken_summary_reports_the_cut_and_only_counts_of_what_came() {
    let mut node = summarizing(&[
        json!({"type": "response.created"}),
        opened(0, message("")),
        word(0, "비밀  "),
        word(0, "🦆\n"),
        word(0, "\t\u{3000}"),
    ]);
    let pieces = node.says.as_mut().unwrap();
    let mut first = pieces.pop_front().unwrap();
    first.extend(pieces.pop_front().unwrap());
    pieces.push_front(first);
    pieces.back_mut().unwrap().extend(b"data: unfinished");
    node.cut = Some(Cut {
        after: 4,
        fails: None,
    });
    let Report::End {
        events: 0,
        end: End::Cut(why),
        evidence,
    } = node.reported(&assigned())
    else {
        panic!("a transport failure with no summary delivered")
    };
    assert_eq!(evidence.outcome, Use::Unconfirmed);
    assert_eq!(
        why,
        "the connection closed; summary: provider events=5, characters=8, trailing blanks=3"
    );
}

#[test]
fn a_broken_summary_still_reports_the_cut_when_the_adapter_cannot_finish() {
    let mut node = summarizing(&words());
    node.cut = Some(Cut {
        after: 2,
        fails: Some(model_adapter_openai::PROGRAM),
    });
    let Report::End {
        events: 0,
        end: End::Cut(why),
        ..
    } = node.reported(&assigned())
    else {
        panic!("the cut stands")
    };
    assert_eq!(why, "the connection closed");
    let after_cut = node
        .asked
        .iter()
        .rev()
        .take_while(|ask| *ask != halo::HTTP_NEXT);
    assert_eq!(after_cut.filter(|ask| *ask == halo::QUERY_HERE).count(), 1);
}
