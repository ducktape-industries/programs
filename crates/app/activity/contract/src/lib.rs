//! The `activity` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;
pub mod tool;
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
    "Did it go through, and what has somebody been doing? {\"sent\": {\"account\": 18, \"page\": {\"after\": null, \"limit\": 20}}} lists each op an account signed and sent, newest first: when, to which program, and whether it applied. Use it to confirm what someone says they sent, an approval they ran above all. It holds no agent's ops, since an agent signs none (harness's gists says what one did), not what an op said (its program knows), and not why one was refused (the tool network_activity does)."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Nobody has to send it: the next page of what an upgrade began over older rows, which activity books by itself. Any account."
    )]
    CarryOn = 3,
    #[tool_op(
        ends = at_once,
        description = "What the tool network_activity sends: its arguments as the tool takes them (a page's next as cursor), answered as the JSON text the tool shows (json). Without height and position it is a page of Sent, each account by its name. With both it says why the op at that place did not apply, which no program keeps: a node is asked for it over the egress role's service node, so the answer comes blocks later, and it is refused where no node answers that service. It changes nothing.",
        returns = tool::ToolSaid,
        example = examples::tool_op
    )]
    Tool(tool::ToolOp),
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
    #[tool_query(description = "As sent, with the key that signed each op, which for some keys is thousands of digits a row: ask sent unless the key is what you need.", example = examples::acted)]
    Acted {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Used(PageResponse<Used>))]
    #[tool_query(description = "How many ops each account sent each program, a page at a time. used_by answers it for the accounts you name.", example = examples::used)]
    Used { page: PageRequest } = 2,
    #[ask(Reply::Days(PageResponse<Open<Day>>))]
    #[tool_query(description = "How many ops an account sent, day by day, newest first: each UTC day it sent one on (days since 1970) with its 24 hours' counts, so you add them up by the midnights of whoever asks. A day with none is left out.", example = examples::days)]
    Days {
        account: AccountNumber,
        page: PageRequest,
    } = 4,
    #[ask(Reply::UsedBy(Vec<Used>))]
    #[tool_query(description = "How many ops each of these accounts sent each program, account by account in the order asked. An account that sent none has no row.", example = examples::used_by)]
    UsedBy { accounts: Vec<AccountNumber> },
    #[ask(Reply::Sent(PageResponse<Open<Sent>>))]
    #[tool_query(description = "What an account did, newest first, a page at a time: each op it signed and sent, by its block (height), its place in that block (position), its time in milliseconds since 1970, the program it went to and whether it applied. Why one did not apply is with the nodes: the tool network_activity, with its height and position. Empty for an agent, which signs nothing.", example = examples::sent)]
    Sent {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Sent(PageResponse<Open<Sent>>))]
    #[tool_query(description = "What an account sent one program, newest first: the rows of sent that went to the program running under this id now, whatever id it ran under when they were sent. used_by says how many there are in all. Right after an upgrade that has to list older ops first it is refused, wrong_state, until they are: ask again in a while.", example = examples::sent_to)]
    SentTo {
        account: AccountNumber,
        program: ProgramId,
        page: PageRequest,
    },
    #[ask(Reply::SentAt(Option<Open<Sent>>))]
    #[tool_query(description = "The op an account sent at one place of the chain (its block and its position there), as a row of sent; null where it sent none there. Nodes drop their older blocks, and this row stays.", example = examples::sent_at)]
    SentAt {
        account: AccountNumber,
        height: u64,
        position: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Frames(PageResponse<Frame>),
    Used(PageResponse<Used>),
    Days(PageResponse<Open<Day>>),
    UsedBy(Vec<Used>),
    Sent(PageResponse<Open<Sent>>),
    SentAt(Option<Open<Sent>>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["-", "-", "-", "CarryOn", "Tool"]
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
