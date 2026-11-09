//! The rank extension's words: a question asked over items, the rankers each node's owner offers
//! there with their keys sealed to the node, the ask a node is handed, and the items it scores
//! most relevant.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use halo_queue::{Answer, DEFAULT_WAIT, Delivery, EXPIRED, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "rank";

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub owners: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Item {
    pub id: u64,
    pub title: String,
    pub status: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ask {
    pub question: String,
    pub limit: u32,
    pub ranker: Option<String>,
    pub skip_status: Option<Vec<String>>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ranker {
    pub name: String,
    pub url: String,
    pub model: String,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offered {
    pub node: Vec<u8>,
    pub rankers: Vec<Ranker>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub question: String,
    pub limit: u32,
    pub items: Vec<Item>,
    pub ranker: Ranker,
}

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Scored {
    pub id: u64,
    pub title: String,
    pub status: String,
    pub p: f64,
}

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ranked {
    pub ranked: Vec<Scored>,
    pub of: u64,
    pub text: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Ranks items against a question: a node's owner offers rankers there (each a jev endpoint, its model and its key sealed to the node), a program asks over its items, and the node rank names scores each item and answers the most relevant ones."
)]
pub enum Op {
    #[tool_op(description = "A program asks (harness for an agent's tool step): the items, without those whose status skip_status names, scored against the question by the ranker named, or by the first-listed ranker of the first offering node; it answers the limit items scored highest, with a line each in text.", returns = Ranked, example = crate::examples::rank)]
    Rank { ask: Ask, wait: Option<u64> },
    #[tool_op(description = "The node's owner says which rankers the node offers, each named once with its url, model and key sealed to the node for rank; none offers no ranker there.", example = crate::examples::offer)]
    Offer { node: Vec<u8>, rankers: Vec<Ranker> },
    #[tool_op(description = "The node an ask names answers it whole, or fails it.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer },
    #[tool_op(description = "rank's own scheduled run alone: an ask unanswered for its whole wait expires, refusing its program.", example = crate::examples::expire)]
    Expire { id: u64 },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
pub enum Query {
    #[tool_query(description = "The asks named to a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "An ask still open, or null.", example = crate::examples::request)]
    Request { id: u64 },
    #[tool_query(description = "The rankers a node offers, none when it offers none.", example = crate::examples::rankers)]
    Rankers { node: Vec<u8> },
    #[tool_query(description = "Every node's offer, by node key, a page at a time.", example = crate::examples::offers)]
    Offers { page: PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Rankers(Vec<Ranker>),
    Offers(PageResponse<Offered>),
}
