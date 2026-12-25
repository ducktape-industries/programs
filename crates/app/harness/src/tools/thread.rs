//! Tools over the thread itself: every frame of its transcript stays whole in harness, so the
//! model searches it and reads a frame in parts, an input left out of its context window included;
//! and the thread's topic, the one line the agent says it is about, which people read beside it;
//! and a work conversation the agent opens from this one, bound to a place.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unexpected_reply};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ReadTool, Run, Seat, Tool, object, write};
use crate::state::{FRAMES, TOPICS};
use crate::{Frame, Op, PROGRAM, Place};

fn frame(ctx: &QueryCtx, thread: u64, seq: u64) -> Result<Frame, Error> {
    FRAMES
        .get(ctx, &(thread, seq))?
        .ok_or_else(|| not_found(format!("this thread has no frame {seq}")))
}

fn frames(ctx: &QueryCtx, thread: u64, only: Option<u64>) -> Result<Vec<Frame>, Error> {
    if let Some(seq) = only {
        return Ok(vec![frame(ctx, thread, seq)?]);
    }
    let whole = FRAMES.scan(ctx, FRAMES.prefix_of(&thread))?;
    Ok(whole.into_iter().map(|(_, frame)| frame).collect())
}

fn frame_schema(what: &str) -> Value {
    json!({ "type": "integer", "minimum": 1, "description": what })
}

#[derive(Deserialize)]
pub(crate) struct SearchArgs {
    pattern: String,
    frame: Option<u64>,
    around: Option<u64>,
}

pub(crate) struct Search;

struct Line<'a> {
    number: usize,
    start: usize,
    text: &'a str,
}

fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    text.split('\n')
        .enumerate()
        .scan(0, |start, (index, line)| {
            let found = Line {
                number: index + 1,
                start: *start,
                text: line,
            };
            *start += line.len() + 1;
            Some(found)
        })
}

fn excerpt(line: &str, at: usize, len: usize, around: u64) -> String {
    let around = usize::try_from(around).unwrap_or(usize::MAX);
    let start = line.floor_char_boundary(at.saturating_sub(around));
    let end = line.ceil_char_boundary(at.saturating_add(len).saturating_add(around));
    line[start..end].to_owned()
}

fn hits(ctx: &QueryCtx, frame: &Frame, pattern: &str, around: Option<u64>) -> Vec<Value> {
    let text = crate::reading::text(ctx, &frame.body);
    lines(&text)
        .filter_map(|line| {
            let found: Vec<usize> = line.text.match_indices(pattern).map(|(at, _)| at).collect();
            if found.is_empty() {
                return None;
            }
            let offsets: Vec<usize> = found.iter().map(|at| line.start + at).collect();
            let mut hit = json!({ "frame": frame.seq, "line": line.number, "offsets": offsets });
            match around {
                None => hit["text"] = json!(line.text),
                Some(around) => {
                    let excerpts: Vec<String> = found
                        .iter()
                        .map(|at| excerpt(line.text, *at, pattern.len(), around))
                        .collect();
                    hit["excerpts"] = json!(excerpts);
                }
            }
            Some(hit)
        })
        .collect()
}

impl ReadTool for Search {
    const NAME: &'static str = "thread_search";
    const DOING: &'static str = "searching its own record";
    const ICON: &'static str = "search";
    const DESCRIPTION: &'static str = "Find a literal string in this thread's transcript, everything said in it kept whole: what a summary covers, and an input left out of your context because it alone does not fit it. Each matching line comes with its frame, its line number and the byte offsets of the matches, to read around with thread_read.";
    type Args = SearchArgs;

    fn schema() -> Value {
        object(
            json!({
                "pattern": { "type": "string", "description": "the literal text to find" },
                "frame": frame_schema("search only this frame; the whole thread if omitted"),
                "around": { "type": "integer", "minimum": 0, "description": "how many bytes on each side of each match to show; the whole line if omitted" },
            }),
            &["pattern"],
        )
    }

    fn read(ctx: &QueryCtx, seat: &Seat, args: SearchArgs) -> Result<Value, Error> {
        if args.pattern.is_empty() {
            return Err(invalid("a pattern is some text to find"));
        }
        let found: Vec<Value> = frames(ctx, seat.thread, args.frame)?
            .iter()
            .flat_map(|frame| hits(ctx, frame, &args.pattern, args.around))
            .collect();
        Ok(json!({ "hits": found }))
    }
}

#[derive(Deserialize)]
pub(crate) struct ReadArgs {
    frame: u64,
    offset: Option<u64>,
    length: Option<u64>,
}

pub(crate) struct Read;

fn index(at: u64) -> usize {
    usize::try_from(at).unwrap_or(usize::MAX)
}

impl ReadTool for Read {
    const NAME: &'static str = "thread_read";
    const DOING: &'static str = "reading its own record";
    const ICON: &'static str = "book-open";
    const DESCRIPTION: &'static str = "Read one frame of this thread's transcript as text, whole or a byte range of it: an input left out of your context names its frame and size, and thread_search names the frame and offsets of each match.";
    type Args = ReadArgs;

    fn schema() -> Value {
        object(
            json!({
                "frame": frame_schema("the frame to read"),
                "offset": { "type": "integer", "minimum": 0, "description": "the first byte to read; 0 if omitted" },
                "length": { "type": "integer", "minimum": 1, "description": "how many bytes; the rest of the frame if omitted" },
            }),
            &["frame"],
        )
    }

    fn read(ctx: &QueryCtx, seat: &Seat, args: ReadArgs) -> Result<Value, Error> {
        let text = crate::reading::text(ctx, &frame(ctx, seat.thread, args.frame)?.body);
        let wanted = index(args.offset.unwrap_or(0));
        let start = text.floor_char_boundary(wanted);
        let end = match args.length {
            Some(length) => text.ceil_char_boundary(wanted.saturating_add(index(length))),
            None => text.len(),
        };
        Ok(json!({
            "frame": args.frame,
            "offset": start,
            "size": text.len(),
            "text": &text[start..end],
            "rest": text.len() - end,
        }))
    }
}

pub(crate) const TOPIC_MAX: usize = 120;

#[derive(Deserialize)]
pub(crate) struct TopicArgs {
    topic: String,
}

pub(crate) struct Topic;

impl Tool for Topic {
    const NAME: &'static str = "thread_topic";
    const DOING: &'static str = "saying what it is on";
    const ICON: &'static str = "tag";
    const OWN_AFFAIR: bool = true;
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Say in one line what this thread is about and where it stands, for the people who read it beside the thread's name: \"Finding why payments is slow; the timeout change looks like it\". It replaces the topic set before. It is not what the model sees in place of earlier frames.";
    const KIND: Option<crate::ToolKind> = Some(crate::ToolKind::Writes);
    type Args = TopicArgs;

    fn schema() -> Value {
        object(
            json!({
                "topic": {
                    "type": "string",
                    "maxLength": TOPIC_MAX,
                    "description": format!("one line, at most {TOPIC_MAX} characters"),
                },
            }),
            &["topic"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: TopicArgs) -> Result<Run, Error> {
        let topic = args.topic.trim();
        if topic.is_empty() {
            return Err(invalid("a topic is a line of words"));
        }
        if topic.contains(['\n', '\r']) {
            return Err(invalid("a topic is one line"));
        }
        let length = topic.chars().count();
        if length > TOPIC_MAX {
            return Err(invalid(format!(
                "a topic is at most {TOPIC_MAX} characters; this one is {length}"
            )));
        }
        TOPICS.put(ctx, &seat.thread, &topic.to_owned());
        Ok(Run::Done(json!({ "topic": topic })))
    }
}

#[derive(Deserialize)]
pub(crate) struct WorkResource {
    program: String,
    kind: String,
    id: String,
}

#[derive(Deserialize)]
pub(crate) struct WorkArgs {
    channel: Option<String>,
    resource: Option<WorkResource>,
    root: Option<u64>,
    handoff: String,
}

pub(crate) struct Work;

impl Tool for Work {
    const NAME: &'static str = "open_work";
    const DOING: &'static str = "opening work";
    const ICON: &'static str = "split";
    const DESCRIPTION: &'static str = "Open a work conversation of your own, bound to a place: a chat `channel`, or a `resource`'s conversation (its program, kind and id), with `root` for one thread there. It is for work that runs long beside this conversation, not for what this turn can do. It watches nothing by itself: like this one it wakes only for what it hears and what it set up (harness's guide, ## Later, and when something happens). What is heard there goes to it and it alone speaks there from then on, so answer first what you owe at that place. Its first input is `handoff`, which you write: what it is to do and what it needs to know, since it reads nothing of this conversation. When it closes, this conversation is told, with the topic it set. Answers the work conversation's number.";
    const WRITES: bool = true;
    type Args = WorkArgs;

    fn schema() -> Value {
        let resource = object(
            json!({
                "program": { "type": "string", "description": "the resource's program, like ducktape-industries/pages" },
                "kind": { "type": "string", "description": "its kind, as its program names it" },
                "id": { "type": "string", "description": "its id" },
            }),
            &["program", "kind", "id"],
        );
        object(
            json!({
                "channel": { "type": "string", "description": "a chat channel's id; give this or resource" },
                "resource": resource,
                "root": { "type": "integer", "description": "the seq of a thread's first message, to bind that thread alone" },
                "handoff": { "type": "string", "description": "the work conversation's first input: what to do, where its state is, what is decided" },
            }),
            &["handoff"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: WorkArgs) -> Result<Run, Error> {
        let resource = match (args.channel, args.resource) {
            (Some(channel), None) => chat_contract::room(&channel),
            (None, Some(named)) => {
                ::conversations_contract::Resource::new(&named.program, &named.kind, &named.id)
            }
            _ => {
                return Err(invalid(
                    "name its place as a channel or a resource, one of them",
                ));
            }
        };
        let work = Op::OpenWork {
            thread: seat.thread,
            place: Place::of(::conversations_contract::Address::of(resource), args.root),
            handoff: args.handoff,
        };
        Ok(write(ctx.env().program.clone(), abi::encode(&work)))
    }

    fn render(_: &QueryCtx, output: &[u8]) -> Result<Value, Error> {
        let conversation: u64 = abi::decode(output)
            .map_err(|fault| unexpected_reply(PROGRAM, "OpenWork", &fault.sentence))?;
        Ok(json!({
            "conversation": conversation,
            "wakes": "this conversation is told when it closes",
        }))
    }
}
