//! The harness wire both ways: what a provider's events are read as, a turn or a failure, and what of
//! a request reaches Anthropic through its adapter.
use ::program::{BlobId, Principal};
use abi::role::halo::http::Response;
use anthropic_messages::{Ask, Fold, PROVIDER};

use super::*;
use crate::as_sent::to_anthropic;
use crate::pictures::Look;
use crate::{Body, Frame, Role, ServerTool, Thinking};

const MODEL: &str = "claude-sonnet-4-5";

pub(crate) fn adapted(fixture: &str) -> Vec<Vec<u8>> {
    let events = fixture.lines().filter(|line| !line.is_empty());
    crate::as_sent::told::<Fold>(model_wire::Lane::of(PROVIDER, MODEL), events)
        .iter()
        .map(|event| model_wire::sse(event).into_bytes())
        .collect()
}

pub(super) fn told(events: &[Vec<u8>]) -> Partial {
    let mut partial = Partial::new(Wire::Harness);
    for (seq, data) in events.iter().enumerate() {
        partial.next_seq = seq as u64 + 1;
        fold(&mut partial, data);
    }
    partial
}

fn read_through_the_adapter(fixture: &str) -> Answered {
    folded(told(&adapted(fixture)))
}

#[test]
fn an_event_and_a_block_added_later_are_left_out_and_the_turn_the_provider_charged_is_kept() {
    let later = |event: Value| format!("data: {event}\n\n").into_bytes();
    let known = adapted(TEXT);
    let mut grown = known.clone();
    let reply = grown.len() - 1;
    let block = json!({ "block": { "index": 9, "block": { "kind": "chart", "points": [1] } } });
    let delta = json!({ "delta": { "index": 9, "text": "2" } });
    let end = json!({ "end": { "index": 9 } });
    grown.splice(reply..reply, [block, delta, end].map(later));
    grown.insert(2, later(json!({ "progress": { "share": 40 } })));
    let forming = |events: &[Vec<u8>]| told(&events[..events.len() - 1]).said;
    assert_eq!(forming(&grown), forming(&known));
    let (Answered::Reply(read), Answered::Reply(own)) =
        (folded(told(&grown)), folded(told(&known)))
    else {
        panic!("the harness wire reads a turn");
    };
    assert_eq!(read, own);
}

#[test]
fn a_turn_that_ends_with_what_it_said_standing_keeps_every_block_in_its_place() {
    let said = |event: Value| format!("data: {event}\n\n").into_bytes();
    let has_begun = json!({ "block": { "index": 0, "block": { "kind": "unknown" } } });
    let call = json!({ "kind": "tool_use", "id": "c1", "name": "files_list", "input": "{}" });
    let usage = json!({ "input": 1, "output": 2, "cache_read": 3, "cache_write": 0 });
    let events = [
        has_begun,
        json!({ "block": { "index": 1, "block": call } }),
        json!({ "end": { "index": 1 } }),
        json!({ "block": { "index": 9, "block": { "kind": "text", "text": "Done." } } }),
        json!({ "over": { "model": "default", "stop": "end_turn", "usage": usage } }),
    ]
    .map(said);
    assert_eq!(told(&events[..1]).next_seq, 1);
    let Answered::Reply(reply) = folded(told(&events)) else {
        panic!("what was said is the reply");
    };
    let call = Said::ToolUse {
        id: "c1".into(),
        name: "files_list".into(),
        input: "{}".into(),
    };
    assert_eq!(reply.said, [call, Said::Text("Done.".into())]);
    assert_eq!((reply.stop, reply.usage.cache_read), (Stop::EndTurn, 3));
}

#[test]
fn a_413_reads_as_too_large_whatever_its_provider_refused() {
    let failure = model_wire::Failure::new(
        model_wire::Class::Pictures,
        "the request's body is larger than the 33554432 bytes this instance's provider takes",
    );
    let too_large = Response {
        status: 413,
        headers: Vec::new(),
        body: serde_json::to_vec(&failure).unwrap(),
    };
    assert!(matches!(answered(&too_large), Answered::TooLarge(_)));
    assert!(matches!(summarized(&too_large), Summarized::TooLarge(_)));
}

#[test]
fn a_stream_cut_short_fails_through_the_adapter() {
    let cut: String = TEXT
        .lines()
        .take(4)
        .map(|line| format!("{line}\n"))
        .collect();
    let Answered::Failed(text) = read_through_the_adapter(&cut) else {
        panic!("a cut stream fails");
    };
    assert_eq!(
        text,
        "the model's reply ended after 4 events, before the model finished it"
    );
}

#[test]
fn a_reply_that_ran_server_tools_reaches_the_harness_wire_with_the_context_of_its_last_pass() {
    let delta = json!({
        "type": "message_delta",
        "delta": { "stop_reason": "end_turn", "stop_sequence": null },
        "usage": {
            "input_tokens": 21006,
            "output_tokens": 316,
            "iterations": [
                { "type": "message", "input_tokens": 2824, "output_tokens": 104 },
                { "type": "message", "input_tokens": 18182, "output_tokens": 212 }
            ]
        }
    });
    let last = TEXT.lines().nth(6).unwrap();
    let fixture = TEXT.replace(last, &delta.to_string());
    let reply = adapted(&fixture).pop().unwrap();
    assert_eq!(last_pass(&reply), Some(18394));
}

fn frame(seq: u64, body: Body) -> Frame {
    Frame {
        seq,
        height: seq,
        time: seq,
        body,
    }
}

fn post(seq: u64, text: &str) -> Frame {
    let body = Body::Post {
        author: Principal::Account(15),
        text: text.into(),
    };
    frame(seq, body)
}

fn failed_with_a_picture() -> (Vec<(Role, Vec<Frame>)>, Looks) {
    let call = |id: &str, name: &str| Said::ToolUse {
        id: id.into(),
        name: name.into(),
        input: "{}".into(),
    };
    let turn = Body::Turn {
        model: MODEL.into(),
        config: BlobId::Sha256([0; 32]),
        said: vec![call("toolu_1", "gather"), call("toolu_2", "files_read")],
        stop: Stop::ToolUse,
        usage: Usage::default(),
    };
    let result = |call: &str, tool: &str, text: &str, failed: bool| Body::Result {
        call: call.into(),
        tool: tool.into(),
        text: text.into(),
        failed,
    };
    let looked = result("toolu_1", "gather", "one of its calls failed", true);
    let read = result("toolu_2", "files_read", "read", false);
    let groups = vec![
        (Role::User, vec![post(1, "hi")]),
        (Role::Assistant, vec![frame(2, turn)]),
        (Role::User, vec![frame(3, looked), frame(4, read)]),
    ];
    let picture = Look::Image {
        label: "/shared/shot.png".into(),
        media: "image/png".into(),
        part: BlobId::Sha256([1; 32]),
    };
    (groups, Looks::from([(3, vec![picture])]))
}

fn request(header: &Header, groups: Vec<(Role, Vec<Frame>)>, beside: &Beside) -> String {
    let mut text = super::header(header).concat();
    for (at, (role, frames)) in groups.into_iter().enumerate() {
        text.push_str(&message(role, &frames, beside, &Lanes::new(), at == 0));
    }
    text.push_str(&close(&model_wire::Target::Unpinned));
    text
}

#[test]
fn a_header_is_the_text_one_map_writes_with_what_conversations_share_in_parts_of_its_own() {
    let long = "w".repeat(5000);
    let system = [
        "안녕, \"Scout\"\n".to_owned(),
        long.clone(),
        "after".to_owned(),
    ];
    let tools = crate::tools::offers(chat::PROGRAM, &[]);
    for thinking in [None, Some(Thinking::High)] {
        let parts = |cache_key: &str| {
            let header = Header {
                name: MODEL,
                max_tokens: 1024,
                thinking,
                server_tools: &[ServerTool::WebSearch],
                system: &system,
                tools: &tools,
                cache_key,
            };
            super::header(&header)
        };
        let (one, other) = (parts("7"), parts("8"));
        let text = one.concat();
        let asks = text.strip_suffix(",\"messages\":[").unwrap();
        let object = format!("{asks}}}");
        let read: Value = serde_json::from_str(&object).unwrap();
        assert_eq!(read.to_string(), object);
        assert_eq!(read["system"], json!(system));
        assert_ne!(one[0], other[0]);
        assert_eq!(one[1..], other[1..]);
        let shared = format!(",\"{long}\"");
        assert!(one.contains(&shared), "long words stand alone");
    }
}

#[test]
fn a_failed_result_with_a_picture_answers_in_words_and_shows_the_picture_after_the_results() {
    let system = ["You keep notes.".to_owned()];
    let header = Header {
        name: MODEL,
        max_tokens: 1024,
        thinking: None,
        server_tools: &[],
        system: &system,
        tools: &crate::tools::offers(chat::PROGRAM, &[]),
        cache_key: "7",
    };
    let (groups, looks) = failed_with_a_picture();
    let beside = Beside {
        looks,
        ..Beside::default()
    };
    let asked: model_wire::Request =
        serde_json::from_str(&request(&header, groups, &beside)).unwrap();
    let sent = to_anthropic(&asked, Ask::Turn);
    let content = sent["messages"][2]["content"].as_array().unwrap();
    let kinds: Vec<&str> = content
        .iter()
        .map(|block| block["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["tool_result", "tool_result", "text", "image"]);
    assert_eq!(content[0]["is_error"], true);
    assert_eq!(content[0]["content"], "one of its calls failed");
    assert_eq!(content[2]["text"], "/shared/shot.png");
}

fn blank_texts(value: &serde_json::Value) -> usize {
    match value {
        serde_json::Value::Array(items) => items.iter().map(blank_texts).sum(),
        serde_json::Value::Object(fields) => {
            let text = fields.get("text").and_then(|text| text.as_str());
            let blank = fields.get("type").and_then(|kind| kind.as_str()) == Some("text")
                && text.is_some_and(|text| text.trim().is_empty());
            usize::from(blank) + fields.values().map(blank_texts).sum::<usize>()
        }
        _ => 0,
    }
}

#[test]
fn a_blank_text_reaches_anthropic_as_no_block() {
    for blank in ["", "\n", " \t\n"] {
        let system = ["You keep notes.".to_owned(), blank.to_owned()];
        let header = Header {
            name: MODEL,
            max_tokens: 1024,
            thinking: None,
            server_tools: &[],
            system: &system,
            tools: &crate::tools::offers(chat::PROGRAM, &[]),
            cache_key: "7",
        };
        let turn = |said: Vec<Said>| Body::Turn {
            model: MODEL.into(),
            config: BlobId::Sha256([0; 32]),
            said,
            stop: Stop::EndTurn,
            usage: Usage::default(),
        };
        let asks_in_a_messenger = turn(vec![
            Said::Text("Ask it in a messenger. ".into()),
            Said::Cited {
                text: blank.into(),
                citations: vec![r#"{"encrypted_index":"e"}"#.into()],
            },
            Said::Text(blank.into()),
        ]);
        let only_thinks = turn(vec![
            Said::Thinking {
                text: "let me check".into(),
                signature: "sig1".into(),
            },
            Said::Text(blank.into()),
        ]);
        let groups = vec![
            (Role::User, vec![post(1, "hi"), post(2, blank)]),
            (Role::Assistant, vec![frame(3, asks_in_a_messenger)]),
            (Role::User, vec![post(4, "next")]),
            (Role::Assistant, vec![frame(5, only_thinks)]),
            (Role::User, vec![post(6, "and then?")]),
        ];
        let beside = Beside::default();
        let asked = request(&header, groups, &beside);
        let asked: model_wire::Request = serde_json::from_str(&asked).unwrap();
        let sent = to_anthropic(&asked, Ask::Turn);
        assert_eq!(blank_texts(&sent), 0, "{blank:?} in {sent}");
        let content = |message: usize| sent["messages"][message]["content"].clone();
        assert_eq!(
            content(1),
            json!([{ "type": "text", "text": "Ask it in a messenger. " }])
        );
        assert_eq!(content(3), json!([{ "type": "text", "text": "(nothing)" }]));
    }
}
