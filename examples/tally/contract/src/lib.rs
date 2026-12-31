//! tally's contract: what a view or another program links to speak to tally without its code.
mod examples;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::Return;
use program::tools::Described;
use program::{AccountNumber, Interface};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/tally";

/// The longest name and the longest note, in characters.
pub const NAME_AT_MOST: usize = 80;
pub const NOTE_AT_MOST: usize = 500;

/// Something people here keep count of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thing {
    pub id: u64,
    pub name: String,
    pub note: String,
    pub count: u64,
    /// Who put it here.
    pub by: AccountNumber,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "The things people here keep count of. Any account adds one, counts, and changes or removes any."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Add a thing to keep count of, with a name and, where it helps, a note. Its count starts at 0. Returns its id.",
        returns = u64,
        example = examples::add
    )]
    Add { name: String, note: String },
    #[tool_op(
        ends = at_once,
        description = "Add to the count of one thing. Returns its new count.",
        returns = u64,
        example = examples::count
    )]
    Count { id: u64, by: u64 },
    #[tool_op(
        ends = at_once,
        description = "Change what a thing is called and its note, both at once. Its count stays.",
        example = examples::change
    )]
    Change { id: u64, name: String, note: String },
    #[tool_op(
        ends = at_once,
        description = "Remove a thing and its count for good.",
        example = examples::remove
    )]
    Remove { id: u64 },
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
    program::Described,
)]
#[tool_about("The things people here keep count of, and how many of each there are.")]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Things(PageResponse<Thing>))]
    #[tool_query(description = "Every thing with its count, a page at a time, the first added first.", example = examples::things)]
    Things { page: PageRequest },
    #[ask(Reply::Thing(Option<Thing>))]
    #[tool_query(description = "One thing by its id, or null where there is none.", example = examples::thing)]
    Thing { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Things(PageResponse<Thing>),
    Thing(Option<Thing>),
}

pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
}
