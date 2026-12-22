//! tally's contract: what a view or another program links to speak to tally without its code.
mod examples;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, Interface};
use store::{Item, Map};

pub const PROGRAM: &str = "tally";

pub const TOTAL: Item<u64> = Item::new("total");
pub const ADDED: Map<AccountNumber, u64> = Map::new("added/");

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about("One count anyone adds to, kept per account and in total.")]
pub enum Op {
    #[tool_op(
        description = "Add to the count as your own account. Any account may. Returns the new total.",
        returns = u64,
        example = examples::add
    )]
    Add { by: u64 },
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
#[tool_about("The total, and what each account has added.")]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Total(u64))]
    #[reads(TOTAL)]
    #[tool_query(description = "The total of every Add.", example = examples::total)]
    Total,
    #[ask(Reply::Added(u64))]
    #[reads(ADDED)]
    #[tool_query(description = "What one account has added in all.", example = examples::added)]
    Added { account: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Total(u64),
    Added(u64),
}

pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
