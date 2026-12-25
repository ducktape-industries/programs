//! The `activity` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;
pub mod view;

use ::program::abi::open::Open;
use ::program::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/activity";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "An account's record of what it did on chain. Use it to confirm that an op someone said they sent actually applied (an approval they ran, a deploy they scheduled), or to see what an account has been doing. The frames each account acted in, newest first, how many it sent each program and how many it sent each day, as the kernel tells it. Every frame, and every frame by signing key, is the node's to list (/v1/blocks, /v1/activity). Its ops follow a program rename."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Refused: activity follows each program rename as the programs role lands it. A renamed program's frame counts go on under its new id, and each frame's own record keeps the id it called, so there is nothing to migrate.", example = examples::migrate)]
    Migrate {
        height: u64,
        first: Option<(AccountNumber, ProgramId)>,
        last: Option<(AccountNumber, ProgramId)>,
    },
    #[tool_op(ends = at_once, description = "Does nothing and returns true: a program's rename needs no index of the counts kept for it. Anyone.", returns = bool, example = examples::index)]
    Index { limit: u64 },
    #[tool_op(ends = at_once, description = "Count by day the frames kept before activity counted days (Days), limit of them after the last this walk reached. Returns whether the walk is done: until it is, an account's early days read short. Anyone; running it again after the end changes nothing.", returns = bool, example = examples::count_days)]
    CountDays { limit: u64 },
    #[tool_op(
        ends = at_once,
        description = "The next page of what activity's rows from earlier builds need. An upgrade starts it and activity books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Frame {
    pub height: u64,
    pub position: u32,
    pub time: u64,
    pub signer: Vec<u8>,
    pub target: ProgramId,
    pub applied: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Used {
    pub account: AccountNumber,
    pub program: ProgramId,
    pub frames: u64,
}

/// An op an account sent, as [`Frame`] keeps it, without the key that signed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sent {
    pub height: u64,
    pub position: u32,
    pub time: u64,
    pub program: ProgramId,
    pub applied: bool,
}

/// One UTC day an account acted on: the day, counted from 1970, and its frames by hour.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Day {
    pub day: u64,
    pub hours: [u32; 24],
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
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Frames(PageResponse<Frame>))]
    #[tool_query(description = "The frames an account acted in, newest first: height, position, time, signer, target program and whether it applied. signer is a whole public key, for some keys thousands of digits a row: read Sent unless the key is what you need.", example = examples::acted)]
    Acted {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Used(PageResponse<Used>))]
    #[tool_query(description = "How many frames each account sent each program, a page at a time.", example = examples::used)]
    Used { page: PageRequest } = 2,
    #[ask(Reply::Frames(PageResponse<Frame>))]
    #[tool_query(description = "Refused: activity keeps no network-wide list. Every frame is in the node's blocks (/v1/blocks).", example = examples::frames)]
    Frames { page: PageRequest },
    #[ask(Reply::Days(PageResponse<Open<Day>>))]
    #[tool_query(description = "How many frames an account acted in, day by day, newest first: each UTC day it acted on (days since 1970) with its 24 hours' counts, so a reader adds them up by its own midnights. A day with none is left out.", example = examples::days)]
    Days {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::UsedBy(Vec<Used>))]
    #[tool_query(description = "How many frames each of these accounts sent each program, account by account in the order asked and each one's programs in the order of the ids they first had; an account that sent none has no row.", example = examples::used_by)]
    UsedBy { accounts: Vec<AccountNumber> },
    #[ask(Reply::Sent(PageResponse<Open<Sent>>))]
    #[tool_query(description = "What an account did, newest first: each op it sent, by its block (height), its place in that block (position), its time in milliseconds since 1970, the program it went to and whether it applied. Use it to see what someone has been doing or whether an op they said they sent went through. Why one did not apply is the node's to say: harness's network_activity tool with its height and position.", example = examples::sent)]
    Sent {
        account: AccountNumber,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Frames(PageResponse<Frame>),
    Used(PageResponse<Used>),
    Days(PageResponse<Open<Day>>),
    UsedBy(Vec<Used>),
    Sent(PageResponse<Open<Sent>>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["Migrate", "Index", "CountDays", "CarryOn"]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
