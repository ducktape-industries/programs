//! The harness wire (`model-wire`) to the service that runs each provider's adapter: a thread's
//! request in the same parts as any wire, each assistant message with the lane that wrote it, a
//! turn's events folded into a [`Partial`], and the reply the stream ends in taken whole.
use abi::role::halo::http::{Head, Method, Response};
pub(crate) use harness_contract::{harness_model, json_head, summary_head};
use std::collections::BTreeMap;

use model_wire::{Block, Class, Event, Failure, Message, Shown, Tool, UserBlock};

use serde_json::{Value, json};

use super::{Answered, Beside, Header, Summarized, Summary};

use crate::pictures::Look;

use crate::{Body, Flow, Forming, Frame, HarnessNotice, Partial, Role, Said, ToolOffer, tools};

pub(crate) type Lanes = BTreeMap<u64, model_wire::Lane>;

pub(crate) fn close(target: &model_wire::Target) -> String {
    let target = serde_json::to_string(target).expect("a target is JSON");
    format!("],\"target\":{target}}}")
}

pub(crate) fn summarize(target: &model_wire::Target, instruction: &str) -> String {
    let tail = serde_json::json!({
        "target": target,
        "compaction_instruction": instruction,
    });
    let tail = tail.to_string();
    format!("],{}", &tail[1..])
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
        } => vec![
            Shown::Text {
                text: label.clone(),
            },
            Shown::Kept {
                media: media.clone(),
                blobs: blobs.iter().map(|blob| abi::hex(blob.digest())).collect(),
            },
        ],
        Look::Sealed {
            label,
            blob,
            agent,
            node,
        } => vec![
            Shown::Text {
                text: label.clone(),
            },
            Shown::SealedImage {
                media: crate::pictures::Format::Png.media().to_owned(),
                blob: abi::hex(blob.digest()),
                agent: *agent,
                node: abi::hex(node),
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

fn said(block: Block) -> Option<Said> {
    match block {
        Block::Text { text, citations } if citations.is_empty() => Some(Said::Text(text)),
        Block::Text { text, citations } => Some(Said::Cited { text, citations }),
        Block::Reasoning { text, sealed } => Some(Said::Thinking {
            text,
            signature: sealed.unwrap_or_default(),
        }),
        Block::Redacted { sealed } => Some(Said::RedactedThinking(sealed)),
        Block::ToolUse { id, name, input } => {
            let input = untyped(&name, input);
            Some(Said::ToolUse { id, name, input })
        }
        Block::ServerToolUse { id, name, input } => Some(Said::ServerToolUse { id, name, input }),
        Block::ServerToolResult { sealed } => Some(Said::ServerToolResult(sealed)),
        Block::Summary { .. }
        | Block::Image { .. }
        | Block::Kept { .. }
        | Block::Undrawn { .. }
        | Block::Unknown => None,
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
                .flat_map(|frame| user_blocks(frame, beside))
                .collect(),
        }],
        Role::Assistant => frames
            .iter()
            .filter_map(|frame| {
                let Body::Turn { said, model, .. } = &frame.body else {
                    return None;
                };
                let lane = lanes.get(&frame.seq).cloned().unwrap_or_else(|| {
                    model_wire::Lane::of(model_wire::anthropic::PROVIDER, model)
                });
                Some(Message::Assistant {
                    lane,
                    blocks: said.iter().map(block).collect(),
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

fn broken(partial: &mut Partial, reason: String) {
    partial.flow = Flow::Broken { reason };
}

pub(crate) fn last_pass(data: &str) -> Option<u64> {
    match serde_json::from_str::<Event>(data).ok()? {
        Event::Reply(reply) => reply.context,
        _ => None,
    }
}

pub(crate) fn stop_details(data: &str) -> Option<String> {
    match serde_json::from_str::<Event>(data).ok()? {
        Event::Reply(reply) => reply.stop_details,
        _ => None,
    }
}

pub(crate) fn fold(partial: &mut Partial, data: &str) {
    let event = match serde_json::from_str::<Event>(data) {
        Ok(event) => event,
        Err(error) => {
            let reason = format!(
                "event {} is not the harness wire: {error}",
                partial.next_seq
            );
            return broken(partial, reason);
        }
    };
    match event {
        Event::Block { index, block } => opened(partial, index, block),
        Event::Delta { index, text } => grew(partial, index, &text),
        Event::End { index } => ended(partial, index),
        Event::Reply(reply) => took(partial, reply),
        Event::Unknown => {}
        Event::Failed(failure) => partial.flow = stopped(failure),
    }
}

fn stopped(failure: Failure) -> Flow {
    match failure.class {
        Class::Overflow => Flow::Overflowed,
        Class::Wire => Flow::Broken {
            reason: failure.message,
        },
        Class::Dropped
        | Class::Provider
        | Class::Overloaded
        | Class::Limited
        | Class::Refused
        | Class::Unknown => Flow::Failed {
            text: failure.message,
        },
        Class::Pictures => Flow::Pictures {
            text: failure.message,
        },
    }
}

fn took(partial: &mut Partial, reply: model_wire::Reply) {
    partial.model = reply.model;
    partial.said = reply.said.into_iter().filter_map(said).collect();
    partial.forming = Forming::Nothing;
    partial.stop = Some(stop(reply.stop));
    partial.usage = crate::Usage {
        input: reply.usage.input,
        output: reply.usage.output,
        cache_read: reply.usage.cache_read,
        cache_write: reply.usage.cache_write,
    };
    partial.flow = Flow::Ended;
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
            Ok(Event::Block { .. } | Event::Delta { .. } | Event::End { .. } | Event::Unknown) => {
                read += 1;
            }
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
    match whole(response) {
        Ok(reply) => took(&mut partial, reply),
        Err(_) if response.status != 200 => return answered(response),
        Err(failure) => partial.flow = stopped(failure),
    }
    super::folded(partial)
}

fn stop(stop: model_wire::Stop) -> crate::Stop {
    match stop {
        model_wire::Stop::EndTurn | model_wire::Stop::Unknown => crate::Stop::EndTurn,
        model_wire::Stop::ToolUse => crate::Stop::ToolUse,
        model_wire::Stop::MaxTokens => crate::Stop::MaxTokens,
        model_wire::Stop::StopSequence => crate::Stop::StopSequence,
        model_wire::Stop::Pause => crate::Stop::Pause,
        model_wire::Stop::Refusal => crate::Stop::Refusal,
    }
}

enum Place {
    Kept,
    Skipped,
    NotForming,
}

fn place(forming: Forming, index: u64) -> Place {
    match forming {
        Forming::Kept { index: at } if at == index => Place::Kept,
        Forming::Skipped { index: at } if at == index => Place::Skipped,
        Forming::Nothing | Forming::Kept { .. } | Forming::Skipped { .. } => Place::NotForming,
    }
}

fn opened(partial: &mut Partial, index: u64, block: Block) {
    let kept = partial.said.len() as u64;
    if index < kept {
        let reason = format!("block {index} opened after {kept} blocks were said");
        return broken(partial, reason);
    }
    partial.forming = match said(block) {
        Some(said) => {
            partial.said.push(said);
            Forming::Kept { index }
        }
        None => Forming::Skipped { index },
    };
}

fn grew(partial: &mut Partial, index: u64, piece: &str) {
    match place(partial.forming, index) {
        Place::Kept => {}
        Place::Skipped => return,
        Place::NotForming => {
            let reason = format!("a delta for block {index}, which is not the block forming");
            return broken(partial, reason);
        }
    }
    let grown = match partial.said.last_mut() {
        Some(
            Said::Text(text)
            | Said::Cited { text, .. }
            | Said::Thinking { text, .. }
            | Said::ToolUse { input: text, .. }
            | Said::ServerToolUse { input: text, .. },
        ) => text,
        Some(Said::RedactedThinking(_) | Said::ServerToolResult(_)) | None => {
            let reason = format!("a delta for block {index}, which it does not fit");
            return broken(partial, reason);
        }
    };
    grown.push_str(piece);
}

fn ended(partial: &mut Partial, index: u64) {
    match place(partial.forming, index) {
        Place::Kept => partial.forming = Forming::Nothing,
        Place::Skipped => return partial.forming = Forming::Nothing,
        Place::NotForming => {
            let reason = format!("block {index} ended, which is not the block forming");
            return broken(partial, reason);
        }
    }
    if let Some(Said::ToolUse { name, input, .. }) = partial.said.last_mut() {
        let written = match input.is_empty() {
            true => "{}".to_owned(),
            false => std::mem::take(input),
        };
        *input = untyped(name, written);
    }
}
