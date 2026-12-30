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
    /// one as an embedded resource, and how much it takes in one answer ([`files_in_a_line`]). None: it was
    /// seen to read none, or nobody tried, and it is told in words that there is such a file.
    pub reads: Later<Option<Open<Reads>>>,
}

const MIB: u64 = 1024 * 1024;

/// The longest line that every agent tried so far took from an MCP server. It is what the protocol's own
/// package for TypeScript takes, in bytes.
pub const SHORTEST_LINE: u64 = 10 * MIB;

/// How many bytes the files of one answer may have together for an agent that takes no longer line than
/// `longest` from an MCP server. An answer is one line, with its files as base64 and a mebibyte left for the
/// words beside them. On a longer one an agent closes the server, and with it every tool of the network.
pub const fn files_in_a_line(longest: u64) -> u64 {
    (longest / MIB - 1) * 3 / 4 * MIB
}

/// The newest version seen answering on a network from a person's own computer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tried {
    pub version: String,
    /// The systems it ran on, in words.
    pub systems: Vec<String>,
}
