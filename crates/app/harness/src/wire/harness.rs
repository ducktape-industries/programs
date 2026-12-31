//! The harness wire (`model-wire`), as `model` hands it to each provider's adapter: a thread's request in
//! parts (a header, one part per message, a close), so that earlier messages are reused blobs, each
//! assistant message with the lane that wrote it, a turn's events folded into a [`Partial`], and the
//! reply the stream ends in taken whole.
use abi::role::halo::http::{Head, Method, Response};
use harness_contract::json_head;
use std::collections::BTreeMap;

use model_wire::words::{of_block, of_user_block};
use model_wire::{Block, Class, Event, Failure, Message, Sealing, Shown, Tool, UserBlock};
use sealed_words::{is_sealed, shut, without_files};
use serde_json::{Value, json};

use super::{Answered, Beside, Header, Summarized, Summary};

use crate::pictures::Look;

use crate::{Body, Flow, Frame, HarnessNotice, Partial, Role, Said, ToolOffer, tools};

pub(crate) type Lanes = BTreeMap<u64, model_wire::Lane>;

pub(crate) fn close(target: &model_wire::Target, sealing: Option<&Sealing>) -> String {
    let target = serde_json::to_string(target).expect("a target is JSON");
    let tail = format!("\"target\":{target}");
    closed(tail, sealing)
}

pub(crate) fn summarize(
    target: &model_wire::Target,
    instruction: &str,
    sealing: Option<&Sealing>,
) -> String {
    let tail = serde_json::json!({
        "target": target,
        "compaction_instruction": instruction,
    });
    let tail = tail.to_string();
    closed(tail[1..tail.len() - 1].to_owned(), sealing)
}

/// What closes a request's messages and comes after them.
fn closed(mut tail: String, sealing: Option<&Sealing>) -> String {
    if let Some(sealing) = sealing {
        let sealing = serde_json::to_string(sealing).expect("a sealing is JSON");
        tail.push_str(",\"sealed\":");
        tail.push_str(&sealing);
    }
    format!("],{tail}}}")
}

pub(crate) fn turn_head() -> Head {
    json_head(Method::Post, model_wire::TURN.into())
}

fn tool(offer: &ToolOffer) -> Tool {
    Tool {
        name: offer.name.clone(),
        description: offer.description.clone(),
        schema: serde_json::from_str(&offer.schema).expect("a tool's schema is JSON"),
    }
}

const A_PART_OF_ITS_OWN: usize = 4096;

/// A text cut where what one conversation is told meets what others are told in the same words, so
/// that those are one blob: words long enough to share stand in a part of their own.
#[derive(Default)]
struct Parts {
    whole: Vec<String>,
    open: String,
}

impl Parts {
    fn say(&mut self, words: &str) {
        if words.len() >= A_PART_OF_ITS_OWN {
            self.cut();
        }
        self.open.push_str(words);
        if self.open.len() >= A_PART_OF_ITS_OWN {
            self.cut();
        }
    }

    fn cut(&mut self) {
        if !self.open.is_empty() {
            self.whole.push(std::mem::take(&mut self.open));
        }
    }
}

/// The opening of a request in the parts it is kept in, one text when joined.
pub(crate) fn header(header: &Header) -> Vec<String> {
    let tools: Vec<Tool> = header.tools.iter().map(tool).collect();
    let server_tools: Vec<&str> = header.server_tools.iter().map(|tool| tool.word()).collect();
    let mut parts = Parts::default();
    parts.say(&format!(
        "{{\"cache_key\":{},\"max_tokens\":{},\"model\":{},\"server_tools\":{},\"system\":[",
        json!(header.cache_key),
        header.max_tokens,
        json!(header.name),
        json!(server_tools),
    ));
    parts.cut();
    for (n, block) in header.system.iter().enumerate() {
        let comma = if n == 0 { "" } else { "," };
        parts.say(&format!("{comma}{}", json!(block)));
    }
    parts.say("],");
    if let Some(thinking) = header.thinking {
        parts.say(&format!("\"thinking\":{},", json!(thinking.word())));
    }
    parts.say(&format!("\"tools\":{},\"messages\":[", json!(tools)));
    parts.cut();
    parts.whole
}

fn shown(look: &Look) -> Vec<Shown> {
    match look {
        Look::Image { label, media, part } => vec![
            Shown::Text {
                text: label.clone(),
            },
            Shown::Image {
                media: media.clone(),
                data: crate::reading::placeholder(part),
            },
        ],
        Look::Kept {
            label,
            media,
            blobs,
            ..
        } => vec![
            Shown::Text {
                text: label.clone(),
            },
            Shown::Kept {
                media: media.clone(),
                blobs: blobs.iter().map(|blob| abi::hex(blob.digest())).collect(),
            },
        ],
        Look::Words(text) => vec![Shown::Text { text: text.clone() }],
    }
}

fn user_blocks(frame: &Frame, beside: &Beside) -> Vec<UserBlock> {
    let looks = beside.looks(frame);
    let shows = || looks.iter().flat_map(shown);
    match &frame.body {
        Body::Heard { items } => {
            let text = super::heard::heard_at(items, frame.time);
            let mut blocks = vec![UserBlock::Text { text }];
            blocks.extend(shows().map(UserBlock::from));
            blocks
        }
        Body::Harness {
            notice: HarnessNotice::ToolsChanged { defined, withdrawn },
        } => vec![UserBlock::Tools {
            defined: defined.iter().map(tool).collect(),
            withdrawn: withdrawn.clone(),
        }],
        Body::Harness { notice } => {
            let text = super::notice::notice_at(notice, frame.time);
            let mut blocks = vec![UserBlock::Text { text }];
            blocks.extend(shows().map(UserBlock::from));
            blocks
        }
        #[allow(deprecated)]
        Body::Post { text, .. } | Body::Light { text, .. } => {
            let mut blocks = vec![UserBlock::Text { text: text.clone() }];
            blocks.extend(shows().map(UserBlock::from));
            blocks
        }
        Body::Refused { call, problem, .. } => vec![UserBlock::Result {
            call: call.clone(),
            failed: true,
            content: vec![Shown::Text {
                text: problem.clone(),
            }],
        }],
        Body::Result {
            call, text, failed, ..
        } => {
            let mut content = vec![Shown::Text { text: text.clone() }];
            content.extend(shows());
            vec![UserBlock::Result {
                call: call.clone(),
                failed: *failed,
                content,
            }]
        }
        Body::Receipt { call, .. } => vec![UserBlock::Result {
            call: call.clone(),
            failed: false,
            content: vec![Shown::Text {
                text: Body::RECEIPT.to_owned(),
            }],
        }],
        Body::Arrived {
            call,
            tool,
            text,
            failed,
        } => {
            let text = Body::arrived(call, tool, beside.asked(call), text, *failed);
            let mut blocks = vec![UserBlock::Text { text }];
            blocks.extend(shows().map(UserBlock::from));
            blocks
        }
        Body::Read {
            call,
            tool,
            blob,
            at,
            ..
        } => vec![UserBlock::Text {
            text: Body::arrived(
                call,
                tool,
                beside.asked(call),
                &crate::reading::shown(*at, blob),
                false,
            ),
        }],
        Body::Turn { .. } | Body::Notice { .. } | Body::Compaction { .. } => Vec::new(),
    }
}

/// A frame's blocks as an app of its talk's person is to decrypt them: an encrypted text that stands in
/// what others wrote stays shut there, and files the model refused a request over are words.
fn told(frame: &Frame, beside: &Beside) -> Vec<UserBlock> {
    let mut blocks = user_blocks(frame, beside);
    if beside.of_others.contains(&frame.seq) {
        for block in &mut blocks {
            of_user_block(block, &mut shut);
        }
    }
    let left_out = beside.files_left_out.as_ref();
    if let Some(left_out) = left_out.filter(|left_out| frame.seq <= left_out.through) {
        let why = format!(
            "\n(files not shown, as the model refused a request with them: {})",
            left_out.why
        );
        for block in &mut blocks {
            of_user_block(block, &mut |text| without_files(text, &why));
        }
    }
    blocks
}

/// A turn's blocks, whose own texts each stand encrypted whole: what a tool was called with in the clear
/// holds none.
fn written(frame: &Frame, said: &[Said], beside: &Beside) -> Vec<Block> {
    let mut blocks: Vec<Block> = said.iter().map(block).collect();
    if beside.of_others.contains(&frame.seq) {
        for block in &mut blocks {
            of_block(block, &mut |text| match is_sealed(text) {
                true => text.to_owned(),
                false => shut(text),
            });
        }
    }
    blocks
}

/// The call a block of what a provider's own tool answered stands for.
pub(crate) fn answers(block: &str) -> Option<String> {
    let value: Value = serde_json::from_str(block).ok()?;
    value["tool_use_id"].as_str().map(str::to_owned)
}

/// What came of a call, for the turn that made it and still goes on.
pub(crate) fn returned(body: &Body, looks: &[Look]) -> Option<String> {
    let (call, text, failed) = match body {
        Body::Refused { call, problem, .. } => (call, problem.clone(), true),
        Body::Arrived {
            call, text, failed, ..
        } => (call, text.clone(), *failed),
        Body::Read { call, blob, at, .. } => (call, crate::reading::shown(*at, blob), false),
        _ => return None,
    };
    let mut content = vec![Shown::Text { text }];
    content.extend(looks.iter().flat_map(shown));
    let block = UserBlock::Result {
        call: call.clone(),
        failed,
        content,
    };
    Some(serde_json::to_string(&block).expect("a block is JSON"))
}

pub(crate) fn block(said: &Said) -> Block {
    match said {
        Said::Text(text) => Block::Text {
            text: text.clone(),
            citations: Vec::new(),
        },
        Said::Cited { text, citations } => Block::Text {
            text: text.clone(),
            citations: citations.clone(),
        },
        Said::Thinking { text, signature } => Block::Reasoning {
            text: text.clone(),
            sealed: (!signature.is_empty()).then(|| signature.clone()),
        },
        Said::RedactedThinking(data) => Block::Redacted {
            sealed: data.clone(),
        },
        Said::ToolUse { id, name, input } => Block::ToolUse {
            id: id.clone(),
            name: name.clone(),
            input: input.clone(),
        },
        Said::ServerToolUse { id, name, input } => Block::ServerToolUse {
            id: id.clone(),
            name: name.clone(),
            input: input.clone(),
        },
        Said::ServerToolResult(block) => Block::ServerToolResult {
            sealed: block.clone(),
        },
    }
}

fn untyped(tool: &str, input: String) -> String {
    match serde_json::from_str::<Value>(&input) {
        Ok(mut value) => {
            tools::untyped_read(tool, &mut value);
            value.to_string()
        }
        Err(_) => input,
    }
}

pub(crate) fn message(
    role: Role,
    frames: &[Frame],
    beside: &Beside,
    lanes: &Lanes,
    first: bool,
) -> String {
    let messages: Vec<Message> = match role {
        Role::User => vec![Message::User {
            blocks: frames
                .iter()
                .flat_map(|frame| told(frame, beside))
                .collect(),
        }],
        Role::Assistant => frames
            .iter()
            .filter_map(|frame| {
                let Body::Turn { said, model, .. } = &frame.body else {
                    return None;
                };
                let lane = lanes
                    .get(&frame.seq)
                    .cloned()
                    .unwrap_or_else(|| model_wire::Lane::of(super::ASKED_BEFORE_LANES, model));
                Some(Message::Assistant {
                    lane,
                    blocks: written(frame, said, beside),
                })
            })
            .collect(),
    };
    let text = messages
        .iter()
        .map(|message| serde_json::to_string(message).expect("a message is JSON"))
        .collect::<Vec<_>>()
        .join(",");
    match first {
        true => text,
        false => format!(",{text}"),
    }
}

pub(crate) fn summary_message(
    lane: model_wire::Lane,
    text: &str,
    sealed: Option<String>,
) -> String {
    let summary = Block::Summary {
        text: text.to_owned(),
        sealed,
    };
    let message = Message::Assistant {
        lane,
        blocks: vec![summary],
    };
    serde_json::to_string(&message).expect("a message is JSON")
}

pub(crate) fn unsealed_summary(text: String) -> String {
    let summary = model_wire::Summarized {
        model: None,
        usage: None,
        text,
        sealed: None,
        lane: model_wire::Lane::default(),
        tokens: 0,
    };
    serde_json::to_string(&summary).expect("a summary is JSON")
}

pub(crate) fn own_summary(block: &str, by: Option<(String, Option<String>)>) -> String {
    let summary: model_wire::Summarized = match serde_json::from_str(block) {
        Ok(summary) => summary,
        Err(_) => model_wire::Summarized {
            model: None,
            usage: None,
            text: block.to_owned(),
            sealed: None,
            lane: model_wire::Lane::default(),
            tokens: 0,
        },
    };
    let mut lane = summary.lane;
    if let Some((service, account)) = by {
        lane.service = Some(service);
        lane.account = account;
    }
    summary_message(lane, &summary.text, summary.sealed)
}

pub(crate) fn failure(response: &Response) -> Failure {
    serde_json::from_slice(&response.body).unwrap_or_else(|_| {
        let words = format!("the model answered {}", response.status);
        Failure::new(Class::Provider, words)
    })
}

pub(crate) fn answered(response: &Response) -> Answered {
    if response.status == 200 {
        return Answered::Failed(
            "the model's service answered a turn whole, not as a stream".into(),
        );
    }
    let failure = failure(response);
    if response.status == super::TOO_LARGE {
        return Answered::TooLarge(failure.message);
    }
    match failure.class {
        Class::Overflow => Answered::Overflow,
        Class::Pictures => Answered::Pictures(failure.message),
        Class::Dropped
        | Class::Provider
        | Class::Overloaded
        | Class::Wire
        | Class::Limited
        | Class::Refused
        | Class::Unknown => Answered::Failed(failure.message),
    }
}

pub(crate) fn summarized(response: &Response) -> Summarized {
    if response.status != 200 {
        let failure = failure(response);
        if response.status == super::TOO_LARGE {
            return Summarized::TooLarge(failure.message);
        }
        return match failure.class {
            Class::Overflow => Summarized::Overflow,
            Class::Pictures => Summarized::Pictures(failure.message),
            Class::Refused => Summarized::Refused(failure.message),
            Class::Dropped
            | Class::Provider
            | Class::Overloaded
            | Class::Wire
            | Class::Limited
            | Class::Unknown => Summarized::Failed(failure.message),
        };
    }
    match serde_json::from_slice::<model_wire::Summarized>(&response.body) {
        Ok(summary) => Summarized::Summary(Summary {
            model: summary.model.clone(),
            usage: summary.usage.as_ref().map(|usage| crate::Usage {
                input: usage.input,
                output: usage.output,
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
            }),
            tokens: summary.tokens,
            block: serde_json::to_string(&summary).expect("a summary is JSON"),
        }),
        Err(error) => Summarized::Failed(format!("the summary is not the harness wire: {error}")),
    }
}

pub(crate) fn learned(response: &Response) -> Result<Option<u64>, String> {
    if response.status != 200 {
        return Err(failure(response).message);
    }
    let model: model_wire::Model = serde_json::from_slice(&response.body)
        .map_err(|error| format!("the model's record is not the harness wire: {error}"))?;
    Ok(model.window)
}

pub(crate) fn fold(partial: &mut Partial, data: &str) {
    match serde_json::from_str::<Event>(data) {
        Ok(event) => harness_contract::fold(partial, event, untyped),
        Err(error) => {
            let reason = format!(
                "event {} is not the harness wire: {error}",
                partial.next_seq
            );
            partial.flow = Flow::Broken { reason };
        }
    }
}

pub(crate) fn last_pass(data: &str) -> Option<u64> {
    match serde_json::from_str::<Event>(data).ok()? {
        Event::Reply(reply) => reply.context,
        _ => None,
    }
}

/// The call whose result a whole turn says that its agent took.
pub(crate) fn had(data: &str) -> Option<String> {
    match serde_json::from_str::<Event>(data).ok()? {
        Event::Had { call } => Some(call),
        _ => None,
    }
}

pub(crate) fn over(data: &str) -> Option<model_wire::Over> {
    match serde_json::from_str::<Event>(data).ok()? {
        Event::Over(over) => Some(over),
        _ => None,
    }
}

pub(crate) fn stop_details(data: &str) -> Option<String> {
    match serde_json::from_str::<Event>(data).ok()? {
        Event::Reply(reply) => reply.stop_details,
        _ => None,
    }
}

// a turn's answer delivered whole: the reply its stream ends in, which is the authority on the
// turn, else the failure that says why there is none
pub(crate) fn whole(response: &Response) -> Result<model_wire::Reply, Failure> {
    if response.status != 200 {
        return Err(failure(response));
    }
    let body = String::from_utf8_lossy(&response.body);
    let events = body.split("\n\n");
    let mut read = 0;
    for data in events.filter_map(|event| model_wire::event_data(event.as_bytes())) {
        match serde_json::from_str::<Event>(&data) {
            Ok(Event::Reply(reply)) => return Ok(reply),
            Ok(Event::Failed(failure)) => return Err(failure),
            Ok(
                Event::Block { .. }
                | Event::Delta { .. }
                | Event::End { .. }
                | Event::Over(_)
                | Event::Had { .. }
                | Event::UnderWay { .. }
                | Event::Unknown,
            ) => read += 1,
            Err(error) => {
                let message = format!("event {read} is not the harness wire: {error}");
                return Err(Failure::new(Class::Wire, message));
            }
        }
    }
    let message =
        format!("the model's reply ended after {read} events, before the model finished it");
    Err(Failure::new(Class::Dropped, message))
}

pub(crate) fn whole_turn(response: &Response) -> Answered {
    let mut partial = Partial::new(crate::Wire::Harness);
    let mut folds = |event| harness_contract::fold(&mut partial, event, untyped);
    match whole(response) {
        Ok(reply) => folds(Event::Reply(reply)),
        Err(_) if response.status != 200 => return answered(response),
        Err(failure) => folds(Event::Failed(failure)),
    }
    super::folded(partial)
}
