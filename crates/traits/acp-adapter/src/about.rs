//! What a person and the program that runs the agent know of a product before it is started.
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::Reads;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct About {
    /// The word it is asked for by, like `claude-code`.
    pub product: String,
    /// What its maker calls it.
    pub name: String,
    pub maker: String,
    /// What the file is called that it is started by. A command somebody approved is the product's where
    /// its file has one of these names.
    pub files: Vec<String>,
    /// What the maker's terms say of using it and its plans this way, where they say it, and what they
    /// leave open.
    pub terms: String,
    /// None: it has not been seen answering on a network yet.
    pub tried: Option<Tried>,
    /// How a sign-in or a key that the agent can hold begins. Whatever begins so is left out of what it
    /// is shown saying.
    pub sign_ins: Vec<String>,
    /// The files beside images that its models were seen to read where a tool of an MCP server answered with
    /// one as an embedded resource, and how much it takes in one answer. None: nobody tried.
    pub reads: Later<Option<Open<Reads>>>,
}

/// The newest version seen answering on a network from a person's own computer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tried {
    pub version: String,
    /// The systems it ran on, in words.
    pub systems: Vec<String>,
}
