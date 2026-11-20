//! The files node device's words: a reader's search of a sealed folder of the company layout,
//! sealed to the folder's node device and named to its node, and the hits that device answers
//! sealed back to the reader's device; neither the query nor the hits read on the chain.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "files-search";
pub const DEVICE: &str = "files";
pub const QUERY: &str = "files-search/query/v1";
pub const HITS: &str = "files-search/hits/v1";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub wrapped: Vec<u8>,
    pub nonce: [u8; 24],
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub id: u64,
    pub folder: String,
    pub asker: u64,
    pub node: Vec<u8>,
    pub to: [u8; 32],
    pub query: Sealed,
    pub asked: u64,
    pub expires: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answer {
    Hits(Sealed),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Search {
    Pending(Asked),
    Answered { asker: u64, answer: Answer },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Searches a sealed folder of the company layout on the folder's node device: a reader's query goes sealed to the company node's files device, which checks the reader reads the folder, searches its own index of it and answers the hits sealed to the reader's device. A search and its answer are kept until its wait runs out."
)]
pub enum Op {
    #[tool_op(description = "Asks node, the halo key of the folder's node device, to search folder: query sealed to that device's agreement key (wrap and body bound to the folder and the asker), the hits to be sealed to to, the agreement key of the asker's own files device. Refused when no files placement runs on node. Kept for wait blocks (64 if omitted), then dropped answered or not. Returns the search's id, which Search reads.", returns = u64, example = crate::examples::search)]
    Search {
        folder: String,
        node: Vec<u8>,
        to: [u8; 32],
        query: Sealed,
        wait: Option<u64>,
    },
    #[tool_op(description = "The node a search names answers it: hits sealed to its asker's device, or why it failed.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer },
    #[tool_op(description = "files-search's own scheduled run alone: drops a search whose wait ran out, answered or not.", example = crate::examples::expire)]
    Expire { id: u64 },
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
pub enum Query {
    #[ask(Reply::Pending(PageResponse<Asked>))]
    #[tool_query(description = "The searches named to a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Search(Option<Search>))]
    #[tool_query(description = "A search still kept, pending or answered, or null once its wait ran out.", example = crate::examples::search_of)]
    Search { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Pending(PageResponse<Asked>),
    Search(Option<Search>),
}

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
}
