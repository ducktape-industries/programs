//! A turn whose asker acts only on whole calls: what lands before its end, what lands with it, and
//! what is said on the attempt's feed meanwhile, over a node that has feeds and one that has none,
//! where the words land as they come instead. And where the asker has had enough: after a whole call,
//! before a word of what follows it was said.
use model_wire::forming::{Forming, Hears, Lands, Lines, joined};
use model_wire::{Block, Event as Spoken};

use super::*;

fn forming() -> Forming {
    Forming {
        lands: Lands::Whole,
        hears: Hears::Everyone,
    }
}

fn asked_as(says: &[Value], forming: &Forming) -> Node {
    let mut node = Node::streaming_a_turn_of_openai(says);
    let mut ask: Ask = abi::decode(&node.call.ask).unwrap();
    ask.head.headers.push(forming.header());
    node.call.ask = abi::encode(&ask);
    node
}

fn asked_so(says: &[Value]) -> Node {
    asked_as(says, &forming())
}

pub(super) fn opened(at: u64, item: Value) -> Value {
    json!({ "type": "response.output_item.added", "output_index": at, "item": item })
}

fn done(at: u64, item: Value) -> Value {
    json!({ "type": "response.output_item.done", "output_index": at, "item": item })
}

pub(super) fn message(text: &str) -> Value {
    json!({
        "type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
        "content": [{ "type": "output_text", "text": text, "annotations": [] }],
    })
}

fn call_of(arguments: &str) -> Value {
    json!({
        "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "files_read",
        "arguments": arguments, "status": "completed",
    })
}

pub(super) fn word(at: u64, text: &str) -> Value {
    json!({
        "type": "response.output_text.delta", "output_index": at, "content_index": 0,
        "item_id": "msg_1", "delta": text,
    })
}

fn a_call(at: u64) -> [Value; 4] {
    let piece = |text: &str| {
        json!({
            "type": "response.function_call_arguments.delta", "output_index": at,
            "item_id": "fc_1", "delta": text,
        })
    };
    [
        opened(at, call_of("")),
        piece("{\"path\":"),
        piece("\"/a\"}"),
        done(at, call_of("{\"path\":\"/a\"}")),
    ]
}

pub(super) fn completed(output: &[Value]) -> Value {
    json!({
        "type": "response.completed",
        "response": {
            "id": "resp_1", "model": "gpt-test", "status": "completed", "output": output,
            "usage": { "input_tokens": 1, "output_tokens": 1 },
        },
    })
}

pub(super) fn words() -> Vec<Value> {
    vec![
        opened(0, message("")),
        word(0, "Hel"),
        word(0, "lo"),
        done(0, message("Hello")),
    ]
}

fn read(lines: &[u8]) -> Vec<Spoken> {
    let text = String::from_utf8(lines.to_vec()).unwrap();
    let events = text.split("\n\n").filter(|event| !event.is_empty());
    events
        .map(|event| {
            let data = model_wire::event_data(event.as_bytes()).unwrap();
            serde_json::from_str(&data).unwrap()
        })
        .collect()
}

enum Ended {
    With(Vec<Spoken>),
    Cut,
    Rested,
}

fn said(events: &[contract::Event]) -> Vec<Spoken> {
    events.iter().flat_map(|event| read(&event.data)).collect()
}

fn landed(node: &Node) -> (Vec<Vec<Spoken>>, u64, Ended) {
    let mut batches = Vec::new();
    for op in &node.landed {
        let Op::Report { report, .. } = op else {
            panic!("{op:?}");
        };
        match report {
            Report::Events(events) => batches.push(said(events)),
            Report::Completed {
                last,
                events,
                output,
                ..
            } => {
                let response: halo::http::Response = abi::decode(output).unwrap();
                assert_eq!((response.status, response.body.len()), (200, 0));
                return (batches, *events, Ended::With(said(last)));
            }
            Report::End {
                events,
                end: End::Cut(_),
                ..
            } => return (batches, *events, Ended::Cut),
            Report::Rested { .. } => {
                let events = batches.iter().map(Vec::len).sum::<usize>();
                return (batches, events as u64, Ended::Rested);
            }
            other => panic!("{other:?}"),
        }
    }
    panic!("the call never ended");
}

fn is_the_reply(ended: &Ended) -> bool {
    matches!(ended, Ended::With(last) if matches!(last.as_slice(), [Spoken::Reply(_)]))
}

fn text(event: &Spoken) -> Option<&str> {
    match event {
        Spoken::Delta { text, .. } => Some(text),
        _ => None,
    }
}

#[test]
fn an_answer_of_words_alone_lands_once_as_its_reply() {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    let mut node = asked_so(&says);
    node.runs(&assigned()).unwrap();
    let (batches, events, end) = landed(&node);
    assert_eq!((batches.len(), events), (0, 1));
    let Ended::With(last) = end else {
        panic!("the answer was cut");
    };
    let [Spoken::Reply(reply)] = last.as_slice() else {
        panic!("{last:?}");
    };
    let hello = Block::Text {
        text: "Hello".into(),
        citations: Vec::new(),
    };
    assert_eq!(reply.said, [hello]);
    assert_eq!(node.landed.len(), 1);
}

#[test]
fn a_call_lands_as_it_ends_with_all_before_it_and_the_reply_with_the_end() {
    let mut says = words();
    says.extend(a_call(1));
    says.push(completed(&[message("Hello"), call_of("{\"path\":\"/a\"}")]));
    let mut node = asked_so(&says);
    node.runs(&assigned()).unwrap();
    let (batches, events, end) = landed(&node);
    let [batch] = batches.as_slice() else {
        panic!("{batches:?}");
    };
    let texts: Vec<&str> = batch.iter().filter_map(text).collect();
    assert_eq!(texts, ["Hello", "{\"path\":\"/a\"}"]);
    assert_eq!((batch.len(), events), (6, 7));
    assert!(is_the_reply(&end));
}

#[test]
fn what_was_said_before_a_cut_lands_before_its_end_with_a_call_or_without_one() {
    let mut says = Vec::from(a_call(0));
    says.extend([
        opened(1, message("")),
        word(1, "Now"),
        done(1, message("Now")),
    ]);
    let cut = |says: &[Value]| {
        let mut node = asked_so(says);
        let endless = vec![b'a'; 1 << 20];
        let pieces = BLOCK_BYTES / endless.len() + 1;
        let said = node.says.as_mut().unwrap();
        said.extend(std::iter::repeat_n(endless, pieces));
        node.runs(&assigned()).unwrap();
        landed(&node)
    };
    let (batches, events, end) = cut(&says);
    assert!(matches!(end, Ended::Cut));
    let texts: Vec<&str> = batches.iter().flatten().filter_map(text).collect();
    assert_eq!(texts, ["{\"path\":\"/a\"}", "Now"]);
    assert_eq!(events, 6);
    let (batches, events, end) = cut(&words()[..3]);
    assert!(matches!(end, Ended::Cut));
    let texts: Vec<&str> = batches.iter().flatten().filter_map(text).collect();
    assert_eq!(texts, ["Hello"]);
    assert_eq!((batches.len(), events), (1, 2));
}

#[test]
fn nothing_follows_events_that_did_not_land_but_the_end() {
    let mut says = Vec::from(a_call(0));
    says.extend(a_call(1));
    says.extend([
        opened(2, message("")),
        word(2, "Now"),
        done(2, message("Now")),
    ]);
    let mut node = asked_so(&says);
    node.refuses = Some(1);
    let said = node.says.as_mut().unwrap();
    let at_once: Vec<u8> = said.drain(4..).flatten().collect();
    said.push_back(at_once);
    node.runs(&assigned()).unwrap();
    let (batches, events, end) = landed(&node);
    assert!(matches!(end, Ended::Cut));
    assert_eq!((batches.len(), events), (1, 3));
}

#[test]
fn an_answer_is_said_on_the_feed_of_its_attempt_a_word_as_it_comes() {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    let mut node = asked_so(&says);
    node.runs(&assigned()).unwrap();
    assert_eq!(on_the_feed(&node), ["Hel", "lo"]);
    let mut heard = std::collections::VecDeque::new();
    for event in said_on_the_feed(&node) {
        joined(&mut heard, event);
    }
    let texts: Vec<&str> = heard.iter().filter_map(text).collect();
    assert_eq!(texts, ["Hello"]);
}

fn said_on_the_feed(node: &Node) -> Vec<Spoken> {
    let mut lines = Lines::default();
    let mut said = Vec::new();
    for ask in &node.lane {
        let LaneAsk::Say { feed, bytes } = ask else {
            panic!("{ask:?}");
        };
        assert_eq!(*feed, contract::feed::named(1, 1));
        said.extend(lines.read(bytes));
    }
    said
}

fn on_the_feed(node: &Node) -> Vec<String> {
    let said = said_on_the_feed(node);
    said.iter().filter_map(text).map(str::to_owned).collect()
}

const ARGUMENTS: [&str; 2] = ["{\"path\":", "\"/a\"}"];

fn a_call_then_words() -> Vec<Value> {
    let mut says = Vec::from(a_call(0));
    says.extend([
        opened(1, message("")),
        word(1, "Now"),
        done(1, message("Now")),
    ]);
    says.push(completed(&[call_of("{\"path\":\"/a\"}"), message("Now")]));
    says
}

#[test]
fn an_answer_its_asker_had_enough_of_ends_after_the_whole_call_and_no_word_after_it_was_said() {
    for lands_after in [0, 2] {
        let mut node = asked_so(&a_call_then_words());
        node.enough = Some(0);
        node.lands_after = lands_after;
        node.runs(&assigned()).unwrap();
        let (batches, events, end) = landed(&node);
        assert!(matches!(end, Ended::Rested));
        assert_eq!((batches.len(), events), (1, 3));
        assert_eq!(on_the_feed(&node), ARGUMENTS);
    }
}

#[test]
fn what_follows_a_whole_call_is_said_once_the_chain_says_that_the_answer_goes_on() {
    let mut node = asked_so(&a_call_then_words());
    node.lands_after = 2;
    node.runs(&assigned()).unwrap();
    let (batches, _, end) = landed(&node);
    assert!(is_the_reply(&end));
    assert_eq!(batches.len(), 1);
    assert_eq!(on_the_feed(&node), [ARGUMENTS[0], ARGUMENTS[1], "Now"]);
}

#[test]
fn an_answer_that_is_over_is_heard_whole_though_its_asker_had_enough_at_its_last_call() {
    let mut node = asked_so(&a_call_then_words());
    node.enough = Some(0);
    node.lands_after = 9;
    node.runs(&assigned()).unwrap();
    let (batches, _, end) = landed(&node);
    assert_eq!(batches.len(), 1);
    assert!(is_the_reply(&end));
}

#[test]
fn calls_that_are_whole_before_the_chain_answers_land_together() {
    let mut says: Vec<Value> = (0..3).flat_map(a_call).collect();
    let whole = call_of("{\"path\":\"/a\"}");
    says.push(completed(&[whole.clone(), whole.clone(), whole]));
    let mut node = asked_so(&says);
    node.lands_after = 8;
    node.runs(&assigned()).unwrap();
    let (batches, _, end) = landed(&node);
    assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [3, 6]);
    assert!(is_the_reply(&end));
}

fn each_said(batches: &[Vec<Spoken>]) -> Vec<Vec<&str>> {
    let mut each = Vec::new();
    for batch in batches {
        let said: Vec<&str> = batch.iter().filter_map(text).collect();
        if !said.is_empty() {
            each.push(said);
        }
    }
    each
}

#[test]
fn a_node_without_feeds_is_asked_to_say_once_and_lands_each_word_as_it_comes() {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    let mut node = asked_so(&says);
    node.has_feeds = false;
    node.runs(&assigned()).unwrap();
    let (batches, _, end) = landed(&node);
    assert_eq!(each_said(&batches), [["Hel"], ["lo"]]);
    let Ended::With(last) = end else {
        panic!("the answer was cut");
    };
    let newest = last.last().or_else(|| batches.last()?.last());
    assert!(matches!(newest, Some(Spoken::Reply(_))));
    let tries = node.asked.iter().filter(|asked| *asked == halo::LANE);
    assert_eq!(tries.count(), 1);
}

#[test]
fn a_node_without_feeds_lands_what_it_held_before_it_was_refused() {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    let mut node = asked_so(&says);
    node.has_feeds = false;
    let said = node.says.as_mut().unwrap();
    let at_once: Vec<u8> = said.drain(..2).flatten().collect();
    said.push_front(at_once);
    node.runs(&assigned()).unwrap();
    let (batches, _, _) = landed(&node);
    assert!(matches!(
        batches[0].as_slice(),
        [Spoken::Block { .. }, Spoken::Delta { .. }]
    ));
    assert_eq!(each_said(&batches), [["Hel"], ["lo"]]);
}

#[test]
fn a_node_without_feeds_still_holds_an_answer_its_ask_lets_nobody_hear() {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    let nobody = Forming {
        hears: Hears::Nobody,
        ..forming()
    };
    let mut node = asked_as(&says, &nobody);
    node.has_feeds = false;
    node.runs(&assigned()).unwrap();
    assert_eq!(node.landed.len(), 1);
}

#[test]
fn an_answer_its_ask_lets_nobody_hear_is_said_nowhere() {
    let mut says = words();
    says.push(completed(&[message("Hello")]));
    let nobody = Forming {
        hears: Hears::Nobody,
        ..forming()
    };
    let mut node = asked_as(&says, &nobody);
    node.runs(&assigned()).unwrap();
    assert!(node.lane.is_empty());
    assert!(is_the_reply(&landed(&node).2));
}
