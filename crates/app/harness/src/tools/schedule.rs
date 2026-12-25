//! Tools over runs the agent books for a later time or block: harness books each with the scheduler
//! and, as its block ends, sends its op as the agent; what it did comes back to the conversation that
//! booked it. The agent lists its runs and cancels one before it runs.
use ::program::{Error, ExecCtx, invalid, unexpected_reply};
use serde::Deserialize;
use serde_json::{Value, json};

use super::interface::encoded;
use super::{LISTED, Run, Seat, Tool, ahead, cursor_schema, object, write};
use crate::bookings::{booked_for, newest};
use crate::schema::schema_of;
use crate::{Booking, Op, PROGRAM, Ran};
use borsh_json::discover::program_input as program_schema;

#[derive(Deserialize)]
pub(crate) struct BookArgs {
    time: Option<String>,
    height: Option<u64>,
    #[serde(rename = "in")]
    blocks: Option<u64>,
    program: String,
    op: Value,
}

pub(crate) struct Book;

fn booked(ctx: &ExecCtx, seat: &Seat, args: BookArgs) -> Result<Op, Error> {
    let payload = encoded(ctx, &args.program, &args.op)?;
    let (target, thread) = (args.program, Some(seat.thread));
    let at = |height| Op::Book {
        height,
        target: target.clone(),
        payload: payload.clone(),
        thread,
    };
    match (args.time, args.height, args.blocks) {
        (Some(time), None, None) => Ok(Op::BookAt {
            time: crate::clock::ahead(ctx, &time)?,
            target,
            payload,
            thread,
        }),
        (None, Some(height), None) => Ok(at(height)),
        (None, None, Some(blocks)) => Ok(at(ahead(ctx, blocks)?)),
        (None, None, None) => Err(invalid(
            "a run needs its moment: a time such as 2027-01-04T09:00:00+09:00, in, a number of blocks from the block the call runs in, or a height",
        )),
        _ => Err(invalid(
            "a run is booked for one moment: give time, in or height, not two of them",
        )),
    }
}

impl Tool for Book {
    const NAME: &'static str = "schedule_run";
    const DOING: &'static str = "booking a change";
    const ICON: &'static str = "calendar-clock";
    const OWN_AFFAIR: bool = true;
    const DESCRIPTION: &'static str = "Book an op to run as your own account later: a program and an op as network_call takes them, and its moment: a `time`, which holds however fast or slow blocks come, or `in`, a number of blocks counted from the block the call runs in, or a `height`. As that block ends, harness sends the op as you, and what it did, or why it was refused, arrives in this conversation as a message, so a run booked wakes you then. A post booked so says words you know already. For what you have to look up or decide then, book harness `note_to_self` with what to do as its text: its answer is those words, posted nowhere and notifying nobody, but readable on chain by anyone, so put no secret in them. A run runs once: for something every day, book the next each time you wake. What it did reads as network_call's answer does: an HTTP request the program bound to the egress role answers whole as `status`, `headers` and `body`, any other output in `returned` in the shape network_schema's `returns` gives for the op, and output that does not read so as `unread`, why it does not, with its length in bytes (`len`) and their `sha256`, never the bytes themselves. A refused run is not tried again. Answers the run's entry number, which schedule_list shows and schedule_cancel takes.";
    const WRITES: bool = true;
    type Args = BookArgs;

    fn schema() -> Value {
        object(
            json!({
                "time": { "type": "string", "description": "when to run: the date, the time of day and how far its zone is from UTC, like 2027-01-04T09:00:00+09:00. The run comes in the first block at or past it. Each message you hear says when it came (time=, in UTC)" },
                "in": { "type": "integer", "minimum": 1, "description": "instead of time: how many blocks after the block this call runs in, counted when it runs; valset's block_time says how many milliseconds one takes" },
                "height": { "type": "integer", "description": "instead of time: the block to run at, later than the current one" },
                "program": program_schema(),
                "op": { "description": "the op, in the program's op shape" },
            }),
            &["program", "op"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: BookArgs) -> Result<Run, Error> {
        let book = booked(ctx, seat, args)?;
        Ok(write(ctx.env().program.clone(), abi::encode(&book)))
    }

    fn render(output: &[u8]) -> Result<Value, Error> {
        let entry: u64 = abi::decode(output)
            .map_err(|fault| unexpected_reply(PROGRAM, "Book", &fault.sentence))?;
        Ok(json!({ "entry": entry }))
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
    const DESCRIPTION: &'static str = "Your booked runs, newest first, limit of them (20 if omitted), with pending_only only the ones still waiting: each one's entry number, the block it was booked in, when it runs (`time`, for one booked for a time that waits still, else `height`, the block), its program and op, and once it ran, what it did (`ran`: its block, whether it was refused, and `text`: what the op answered, read as network_call reads it, or why it was refused), or null while it waits. `next` reads the older ones.";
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
