//! Tools over runs the agent books for a later time or block: harness books each with the scheduler
//! and, as its block ends, sends its op as the agent; what it did comes back to the conversation that
//! booked it. The agent lists its runs and cancels one before it runs.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};
use serde::Deserialize;
use serde_json::{Value, json};

use super::interface::encoded;
use super::{LISTED, Reading, Run, Seat, Tool, Write, ahead, cursor_schema, object, write};
use crate::bookings::{booked_for, newest};
use crate::schema::schema_of;
use crate::{Booking, Op, PROGRAM, Ran};
use borsh_json::discover::program_input as program_schema;

#[derive(Deserialize)]
pub(crate) struct BookArgs {
    time: Option<String>,
    height: Option<u64>,
    blocks: Option<u64>,
    program: String,
    op: Value,
}

pub(crate) struct Book;

fn entry_in(output: &[u8]) -> Result<u64, Error> {
    abi::decode(output).map_err(|fault| unexpected_reply(PROGRAM, "Book", &fault.sentence))
}

// Milliseconds between blocks, and whether the network says so: until a vote moves it, valset answers
// null, and a network is founded with one a second unless its founder said otherwise.
fn block_time(ctx: &QueryCtx) -> (u64, bool) {
    use valset_contract::{Query, Reply};
    let valset = ctx.env().role(abi::role::VALIDATORS).cloned();
    let answer = valset.and_then(|valset| ctx.query(valset, &Query::BlockTime));
    match answer {
        Ok(Reply::BlockTime {
            now: Some(millis), ..
        }) => (millis, true),
        _ => (1_000, false),
    }
}

fn about(ctx: &QueryCtx, blocks: u64) -> String {
    let (millis, is_told) = block_time(ctx);
    let span = crate::clock::roughly(blocks.saturating_mul(millis));
    match is_told {
        true => format!("about {span}"),
        false => format!("about {span}, at a block a second"),
    }
}

fn booked(ctx: &ExecCtx, seat: &Seat, args: BookArgs) -> Result<Run, Error> {
    let payload = encoded(ctx, &args.program, &args.op)?;
    let (target, thread) = (args.program, Some(seat.thread));
    let at = |height| Op::Book {
        height,
        target: target.clone(),
        payload: payload.clone(),
        thread,
    };
    let sent = |book: &Op| Write {
        target: ctx.env().program.clone(),
        payload: abi::encode(book),
        rollback: false,
    };
    match (args.time, args.height, args.blocks) {
        (Some(named), None, None) => {
            let (time, zone) = crate::clock::ahead(ctx, &named)?;
            let now = ctx.env().time;
            // in the zone it was named in, where a date taken from another one shows
            let read: Reading = Box::new(move |_, output: &[u8]| {
                Ok(json!({
                    "entry": entry_in(output)?,
                    "time": crate::clock::there(time, zone),
                    "now": crate::clock::there(now, zone),
                    "in": crate::clock::span(time.saturating_sub(now)),
                    "day": crate::clock::day(time, now, zone),
                }))
            });
            let book = Op::BookAt {
                time,
                target,
                payload,
                thread,
            };
            Ok(Run::Read {
                writes: vec![sent(&book)],
                read,
            })
        }
        (None, Some(height), None) => Ok(Run::Write(vec![sent(&at(height))])),
        (None, None, Some(blocks)) => {
            let height = ahead(ctx, blocks)?;
            let now = ctx.env().time;
            let span = about(ctx, blocks);
            let read: Reading = Box::new(move |_, output: &[u8]| {
                Ok(json!({
                    "entry": entry_in(output)?,
                    "height": height,
                    "now": crate::clock::utc(now),
                    "in": span,
                }))
            });
            Ok(Run::Read {
                writes: vec![sent(&at(height))],
                read,
            })
        }
        (None, None, None) => Err(invalid(
            "a run needs its moment: a time such as 2027-01-04T09:00:00+09:00, blocks, a number of them from the block the call runs in, or a height",
        )),
        _ => Err(invalid(
            "a run is booked for one moment: give time, blocks or height, not two of them",
        )),
    }
}

impl Tool for Book {
    const NAME: &'static str = "schedule_run";
    const DOING: &'static str = "booking a change";
    const ICON: &'static str = "calendar-clock";
    const OWN_AFFAIR: bool = true;
    const DESCRIPTION: &'static str = "Do something later, which is also how you remind someone: book an op, such as a post, to run as your own account at a moment you name. It takes a program and an op as network_call takes them, and its moment: a `time`, which holds however fast or slow blocks come, or `blocks`, a number of them counted from the block the call runs in, or a `height`. As that block ends, harness sends the op as you, and what it did, or why it was refused, arrives in this conversation as a message, so a run booked wakes you then. To remind a person, book the post that says it to them, where they asked: it goes out by itself. For what you have to look up or decide then, book harness `note_to_self` with what to do as its text: its answer is those words, which come to you alone, posted nowhere and notifying nobody, but readable on chain by anyone, so put no secret in them. A run runs once: for something every day, book the next each time you wake. Never book looks to catch a change: what has a duck:// link (a file, a branch, a change, a check, a task) wakes you as it changes once a task of yours waits on it with task's await, and a look every few blocks costs a turn each time. What it did reads as network_call's answer does: an HTTP request the program bound to the egress role answers whole as `status`, `headers` and `body`, any other output in `returned` in the shape network_schema's `returns` gives for the op, and output that does not read so as `unread`, why it does not, with its length in bytes (`len`) and their `sha256`, never the bytes themselves. The program judges the op only as it runs, so what it would refuse now it refuses then, and a refused run is not tried again. Answers the run's entry number, which schedule_list shows and schedule_cancel takes, and for a time, that time and the time now, both in the zone you named, how long is between them and which day it is there (today, tomorrow): read them against what was asked.";
    const WRITES: bool = true;
    type Args = BookArgs;

    fn schema() -> Value {
        let general = json!({ "program": chat_contract::PROGRAM, "kind": chat_contract::ROOM, "id": "general" });
        let post = json!({ "post_text": {
            "at": { "resource": general, "anchor": [] },
            "message_id": "doors-open-1",
            "text": "Doors are open!",
        } });
        object(
            json!({
                "time": { "type": "string", "description": "when to run: the date, the time of day and how far its zone is from UTC, like 2027-01-04T09:00:00+09:00 for nine in the morning in Seoul: a clock there as it stands, never turned into UTC first. The run comes in the first block at or past it. Each message you hear says when it came (time=, in UTC)" },
                "blocks": { "type": "integer", "minimum": 1, "description": "instead of time: how many blocks after the block this call runs in, counted when it runs. A block takes about a second or less (valset's block_time), so seconds, minutes and hours are a time" },
                "height": { "type": "integer", "description": "instead of time: the block to run at, later than the current one" },
                "program": program_schema(),
                "op": { "description": format!("the op, in the program's op shape. A post in a room is program {} with {post}, its message_id one of your own that no message has", conversations_contract::PROGRAM) },
            }),
            &["program", "op"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: BookArgs) -> Result<Run, Error> {
        booked(ctx, seat, args)
    }

    fn render(_: &QueryCtx, output: &[u8]) -> Result<Value, Error> {
        Ok(json!({ "entry": entry_in(output)? }))
    }
}

#[derive(Deserialize)]
pub(crate) struct ListArgs {
    limit: Option<u64>,
    pending_only: Option<bool>,
    cursor: Option<String>,
}

fn below(cursor: &str) -> Result<u64, Error> {
    let bytes = design::unhex(cursor).and_then(|bytes| <[u8; 8]>::try_from(bytes).ok());
    bytes
        .map(u64::from_be_bytes)
        .ok_or_else(|| invalid("a cursor is the hex `next` of a page"))
}

pub(crate) struct List;

fn op_of(ctx: &ExecCtx, booking: &Booking) -> Value {
    let read = schema_of(ctx, &booking.target)
        .ok()
        .and_then(|interface| interface.decode_op(&booking.payload).ok());
    read.unwrap_or_else(|| json!({ "hex": abi::hex(&booking.payload) }))
}

fn told(ran: &Ran) -> Value {
    let answer = (!ran.failed).then(|| serde_json::from_str(&ran.text).ok());
    answer.flatten().unwrap_or_else(|| json!(ran.text))
}

fn listed(ctx: &ExecCtx, booking: &Booking) -> Result<Value, Error> {
    let time = booked_for(ctx, booking.entry)?.map(crate::clock::utc);
    let ran = booking
        .ran
        .as_ref()
        .map(|ran| json!({ "height": ran.height, "failed": ran.failed, "text": told(ran) }));
    let height = time.is_none().then_some(booking.height);
    Ok(json!({
        "entry": booking.entry,
        "booked": booking.booked,
        "time": time,
        "height": height,
        "program": booking.target,
        "op": op_of(ctx, booking),
        "ran": ran,
    }))
}

impl Tool for List {
    const NAME: &'static str = "schedule_list";
    const DOING: &'static str = "reading its bookings";
    const ICON: &'static str = "calendar-clock";
    const OWN_AFFAIR: bool = true;
    const DESCRIPTION: &'static str = "Your booked runs, newest first, limit of them (20 if omitted), with pending_only only the ones still waiting: each one's entry number, the block it was booked in, when it runs (`time`, for one booked for a time that waits still, else `height`, the block), its program and op, and once it ran, what it did (`ran`: its block, whether it was refused, and `text`: what the op answered, read as network_call reads it, or why it was refused), or null while it waits. `next` reads the older ones. It lists only what you booked yourself: a change coming to the network's own programs is in the programs program's scheduled, and one that came in its landed.";
    type Args = ListArgs;

    fn schema() -> Value {
        object(
            json!({
                "limit": { "type": "integer", "minimum": 1, "description": "how many runs; 20 if omitted" },
                "pending_only": { "type": "boolean", "description": "only the runs that wait still" },
                "cursor": cursor_schema(),
            }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ListArgs) -> Result<Run, Error> {
        let limit = args.limit.unwrap_or(LISTED);
        if limit == 0 {
            return Err(invalid("a limit is a number of runs from 1"));
        }
        let from = args.cursor.as_deref().map(below).transpose()?;
        let pending = args.pending_only.unwrap_or(false);
        let (found, older) = newest(ctx, seat.agent, from, limit, pending)?;
        let runs = found.iter().map(|booking| listed(ctx, booking));
        let runs = runs.collect::<Result<Vec<Value>, Error>>()?;
        let next = older.map(|entry| abi::hex(&entry.to_be_bytes()));
        Ok(Run::Done(json!({ "runs": runs, "next": next })))
    }
}

#[derive(Deserialize)]
pub(crate) struct CancelArgs {
    entry: u64,
}

pub(crate) struct Cancel;

impl Tool for Cancel {
    const NAME: &'static str = "schedule_cancel";
    const DOING: &'static str = "ending a booking";
    const ICON: &'static str = "calendar-clock";
    const OWN_AFFAIR: bool = true;
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str =
        "Cancel a run you booked, by its entry number, before it runs.";
    const WRITES: bool = true;
    type Args = CancelArgs;

    fn schema() -> Value {
        object(
            json!({ "entry": { "type": "integer", "description": "the run's entry number, as schedule_run answered it" } }),
            &["entry"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: CancelArgs) -> Result<Run, Error> {
        let unbook = Op::Unbook { entry: args.entry };
        Ok(write(ctx.env().program.clone(), abi::encode(&unbook)))
    }
}
