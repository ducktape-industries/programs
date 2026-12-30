//! Tools over the thread itself: every frame of its transcript stays whole in harness, so the
//! model searches it and reads a frame in parts, an input left out of its context window included;
//! and the thread's topic, the one line the agent says it is about, which people read beside it;
//! and a work conversation the agent opens from this one, bound to a place.
use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, not_found, unexpected_reply};
use messaging_trait::Resource;
use serde::Deserialize;
use serde_json::{Value, json};

use super::turn_end::ENDS_TURN;
use super::{ReadTool, Run, Seat, Tool, object, write};
use crate::state::{FRAMES, TOPICS};
use crate::{Body, Frame, Op, PROGRAM, Place};

fn kept(ctx: &QueryCtx, thread: u64, seq: u64) -> Result<Option<Frame>, Error> {
    let frame = FRAMES.get(ctx, &(thread, seq))?;
    Ok(frame.map(|frame| crate::refusals::readable(ctx, thread, frame)))
}

fn frame(ctx: &QueryCtx, thread: u64, seq: u64) -> Result<Frame, Error> {
    kept(ctx, thread, seq)?.ok_or_else(|| not_found(format!("this thread has no frame {seq}")))
}

fn frame_schema(what: &str) -> Value {
    json!({ "type": "integer", "minimum": 1, "description": what })
}

#[derive(Deserialize)]
pub(crate) struct SearchArgs {
    pattern: String,
    frame: Option<u64>,
    around: Option<u64>,
    limit: Option<u64>,
    cursor: Option<String>,
}

pub(crate) struct Search;

const LISTED: u64 = 20;
const LINE_SHOWN: usize = 500;
const MATCHES_SHOWN: usize = 20;
const TEXT_A_PAGE: usize = 1 << 20;
const FRAMES_A_PAGE: u64 = 4096;
const READS_ITS_RECORD: [&str; 2] = [Search::NAME, Read::NAME];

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

fn matched(frame: u64, line: &Line, pattern: &str, around: Option<u64>) -> Option<Value> {
    let found: Vec<usize> = line.text.match_indices(pattern).map(|(at, _)| at).collect();
    let first = *found.first()?;
    let shown = &found[..found.len().min(MATCHES_SHOWN)];
    let offsets: Vec<usize> = shown.iter().map(|at| line.start + at).collect();
    let mut hit = json!({ "frame": frame, "line": line.number, "offsets": offsets });
    if shown.len() < found.len() {
        hit["matches"] = json!(found.len());
    }
    if let Some(around) = around {
        let excerpts: Vec<String> = shown
            .iter()
            .map(|at| excerpt(line.text, *at, pattern.len(), around))
            .collect();
        hit["excerpts"] = json!(excerpts);
        return Some(hit);
    }
    if line.text.len() <= LINE_SHOWN {
        hit["text"] = json!(line.text);
        return Some(hit);
    }
    let end = line.text.floor_char_boundary(first + LINE_SHOWN);
    hit["text"] = json!(&line.text[first..end]);
    hit["line_bytes"] = json!(line.text.len());
    Some(hit)
}

fn answers_its_record(body: &Body) -> bool {
    let (Body::Result { tool, .. }
    | Body::Arrived { tool, .. }
    | Body::Read { tool, .. }
    | Body::Refused { tool, .. }) = body
    else {
        return false;
    };
    READS_ITS_RECORD.contains(&tool.as_str())
}

fn begins_at(cursor: &str) -> Result<(u64, usize), Error> {
    let at = cursor.split_once(':');
    at.and_then(|(frame, line)| Some((frame.parse().ok()?, line.parse().ok()?)))
        .ok_or_else(|| invalid("a cursor is the `next` of a page"))
}

fn search(ctx: &QueryCtx, thread: u64, args: &SearchArgs) -> Result<Value, Error> {
    let (first, last) = match args.frame {
        Some(seq) => (seq, frame(ctx, thread, seq)?.seq),
        None => (1, crate::agents::thread(ctx, thread)?.frames),
    };
    let (from, from_line) = match args.cursor.as_deref().filter(|cursor| !cursor.is_empty()) {
        Some(cursor) => begins_at(cursor)?,
        None => (first, 1),
    };
    let limit = index(args.limit.unwrap_or(LISTED).max(1));
    let mut hits = Vec::new();
    let mut read = 0;
    let mut reached = last;
    let range = Range::new(
        FRAMES.key(&(thread, from.clamp(first, last + 1))),
        Some(FRAMES.key(&(thread, last + 1))),
    );
    for frame in FRAMES.walk(ctx, range.limit(FRAMES_A_PAGE))?.frames() {
        let frame = crate::refusals::readable(ctx, thread, frame?);
        let seq = frame.seq;
        reached = seq;
        let passed_over = args.frame.is_none() & answers_its_record(&frame.body);
        if passed_over {
            continue;
        }
        let text = crate::reading::text(ctx, &frame.body);
        read += text.len();
        let skipped = if seq == from {
            from_line.saturating_sub(1)
        } else {
            0
        };
        for line in lines(&text).skip(skipped) {
            let Some(hit) = matched(seq, &line, &args.pattern, args.around) else {
                continue;
            };
            if hits.len() == limit {
                let next = format!("{seq}:{}", line.number);
                return Ok(json!({ "hits": hits, "next": next }));
            }
            hits.push(hit);
        }
        if read >= TEXT_A_PAGE {
            break;
        }
    }
    let next = (reached < last).then(|| format!("{}:1", reached + 1));
    Ok(json!({ "hits": hits, "next": next }))
}

impl ReadTool for Search {
    const NAME: &'static str = "thread_search";
    const DOING: &'static str = "searching its own record";
    const ICON: &'static str = "search";
    const DESCRIPTION: &'static str = "Find a literal string in this thread's transcript, everything said in it kept whole: what a summary covers, and an input left out of your context because it alone does not fit it. Each matching line comes with its frame, its line number and the byte offsets of its first 20 matches, to read around with thread_read (matches then counts them all); one longer than 500 bytes is cut to the 500 from its first match, line_bytes then naming its length. A page holds at most limit lines (20 if omitted), oldest first, and reads at most 1 MiB of the transcript, so it may hold few or none and still have next: go on with cursor while next is there. What thread_search and thread_read answered before is passed over, since it repeats the transcript, unless frame names it.";
    type Args = SearchArgs;

    fn schema() -> Value {
        object(
            json!({
                "pattern": { "type": "string", "description": "the literal text to find" },
                "frame": frame_schema("search only this frame; the whole thread if omitted"),
                "around": { "type": "integer", "minimum": 0, "description": "how many bytes on each side of each match to show, instead of the line" },
                "limit": { "type": "integer", "minimum": 1, "description": format!("at most this many lines; {LISTED} if omitted") },
                "cursor": super::cursor_schema(),
            }),
            &["pattern"],
        )
    }

    fn read(ctx: &QueryCtx, seat: &Seat, args: SearchArgs) -> Result<Value, Error> {
        if args.pattern.is_empty() {
            return Err(invalid("a pattern is some text to find"));
        }
        search(ctx, seat.thread, &args)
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
                ENDS_TURN: { "type": "boolean", "description": "true where nothing is left for you to do in this turn: it ends here. false where you go on: you are asked again" },
            }),
            &["topic", ENDS_TURN],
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
        crate::private_work::topic_set(ctx, seat.thread);
        Ok(Run::Done(json!({ "ok": true })))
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

/// The conversation an answer of `open_work` says it opened.
pub(crate) fn work_opened(answer: &str) -> Option<u64> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    answer["conversation"].as_u64()
}

pub(crate) struct Work;

impl Tool for Work {
    const NAME: &'static str = "open_work";
    const DOING: &'static str = "opening work";
    const ICON: &'static str = "split";
    const DESCRIPTION: &'static str = "Open a work conversation of your own, bound to a place: a chat `channel`, or a `resource`'s conversation (its program, kind and id), with `root` for one thread there. It is for work that runs long beside this conversation, not for what this turn can do. It watches nothing by itself: like this one it wakes only for what it hears and what it set up (harness's guide, ## Later, and when something happens). What is heard there goes to it and it alone speaks there from then on, but for a thread you wrote in yourself, which stays yours unless you give it as `root`; so answer first what you owe at that place. Opened for anything but a room, it posts in none that people talk in: what it writes for one goes to the conversation of yours that talks there, which says it. Its first input is `handoff`, which you write: what it is to do and what it needs to know, since it reads nothing of this conversation. When it closes, this conversation is told, with the topic it set. Answers the work conversation's number.";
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
        let place = match (args.channel, args.resource) {
            (Some(channel), None) => Place::at(&channel, args.root)?,
            (None, Some(named)) => Place::Resource {
                resource: Resource::new(&named.program, &named.kind, &named.id),
                root: args.root,
            },
            _ => {
                return Err(invalid(
                    "name its place as a channel or a resource, one of them",
                ));
            }
        };
        let work = Op::OpenWork {
            thread: seat.thread,
            place,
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
