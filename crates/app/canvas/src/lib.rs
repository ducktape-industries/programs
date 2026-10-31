//! The `canvas` program: per room, a clock and the ordered log of document diffs pushed to it,
//! each diff kept as opaque text. canvas-view serves Grida's room protocol over it.
mod examples;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use program::Canvas;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "grace/canvas";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entry {
    pub clock: u64,
    pub diff: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Shared canvas rooms: each room keeps a clock and the ordered log of document diffs pushed to it, each diff opaque text."
)]
pub enum Op {
    #[tool_op(
        description = "Append a diff to a room's log under the room's next clock. Any account may push; the room name may not be empty. Returns the clock the diff was stored under.",
        returns = u64,
        example = crate::examples::push
    )]
    Push { room: String, diff: String },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Canvas)]
pub enum Query {
    #[ask(Reply::Entries(Vec<Entry>))]
    #[reads(rules::DIFFS)]
    #[tool_query(
        description = "Every diff of a room whose clock is past after, in clock order.",
        example = crate::examples::since
    )]
    Since { room: String, after: u64 },
    #[ask(Reply::Clock(u64))]
    #[reads(rules::CLOCKS)]
    #[tool_query(
        description = "A room's clock: the clock of its newest diff, 0 for a room never pushed to.",
        example = crate::examples::clock
    )]
    Clock { room: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Entries(Vec<Entry>),
    Clock(u64),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Push { room, diff } => (
            format!("Push a change to {room}"),
            vec![
                field("room", Value::text(room)),
                field("diff", Value::bytes(diff.as_bytes())),
            ],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(describe::variants::<Op>(), ["Push"]);
}
