//! The scheduler program's interface: what the scheduler role is asked (`scheduler_role`), at the role's
//! tags, and beside it what its own screens and older callers send and read.
pub mod tools;

use abi::ProgramId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use scheduler_role::{
    Entry, EntryId, RunRefused, Schedule, When, again_in_turn, again_next_block, next_block,
    run_apart,
};

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Due { entries: Vec<Entry>, next: Option<EntryId> })]
    Due {
        height: u64,
        after: Option<EntryId>,
        limit: Option<u32>,
    },
    #[ask(Reply::Entry(Option<Entry>))]
    Entry { id: EntryId },
    #[ask(Reply::Due { entries: Vec<Entry>, next: Option<EntryId> })]
    Waiting {
        after: Option<EntryId>,
        limit: Option<u32>,
    },
    #[ask(Reply::Line(Vec<ProgramId>))]
    Line,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Due {
        entries: Vec<Entry>,
        next: Option<EntryId>,
    },
    Entry(Option<Entry>),
    Line(Vec<ProgramId>),
}

pub const PROGRAM: &str = "scheduler";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Schedule {
        height: u64,
        target: ::program::ProgramId,
        payload: Vec<u8>,
    },
    Cancel {
        entry: EntryId,
    },
    ScheduleAt {
        time: u64,
        target: ::program::ProgramId,
        payload: Vec<u8>,
    } = 5,
    ScheduleTold {
        when: When,
        target: ::program::ProgramId,
        payload: Vec<u8>,
        told: Vec<u8>,
    },
    /// The next page of the moves an upgrade starts; the scheduler books each itself. Any account.
    CarryOn,
    ScheduleInTurn {
        payload: Vec<u8>,
    },
    /// Every way to book a run, as whoever fills the role takes it.
    Book {
        when: When,
        target: ::program::ProgramId,
        payload: Vec<u8>,
        told: Option<Vec<u8>>,
    },
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Schedule",
            "Cancel",
            "-",
            "-",
            "-",
            "ScheduleAt",
            "ScheduleTold",
            "CarryOn",
            "ScheduleInTurn",
            "Book"
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::SCHEDULER);
    const RETURNS: &'static [::program::schema::Return] =
        <tools::Ops as ::program::tools::Described>::RETURNS;
}
