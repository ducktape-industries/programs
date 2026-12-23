//! The rank extension's words: a question over items, one pool of rankers anyone adds to a node rank
//! runs on, the ask a node is handed and the items it scores. rank's params, where a network states
//! any, are its Config: the labels a slot carries to be asked, and every url a ranker may call.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use halo_queue::{Answer, Delivery, EXPIRED, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "ducktape-industries/rank";

pub const JEV_ENDPOINT: &str = "https://api.typesafe.ai/v1/systemone";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub labels: Vec<String>,
    pub endpoints: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            labels: Vec::new(),
            endpoints: vec![JEV_ENDPOINT.to_owned()],
        }
    }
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
pub enum State {
    Waiting,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pooled {
    pub name: String,
    pub node: Vec<u8>,
    pub url: String,
    pub model: String,
    pub owner: u64,
    pub state: State,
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
    "Picks the relevant few out of many: give it a question and items, and a model scores them. Use it to find related tasks, documents or messages without reading them all. Ranks items against a question from one network pool of rankers: anyone adds a ranker (one of the jev endpoints rank's params name, a model and a key sealed to the node) to any node rank is placed on, that node says it ready once its key opens, and a program's ask goes to the first ready ranker by name on a node whose rank slot's terms take it, the node with the fewest asks open; that node scores each item and answers the most relevant ones, and a ranker whose key jev refuses fails and its ask goes to the next ready one."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "A program asks (harness for an agent's tool step): the items, without those whose status skip_status names, scored against the question by the ranker named, or by the first ready ranker by name; it answers the limit items scored highest, with a line each in text. wait names a number of blocks after which the ask ends unanswered; null, it waits for its node. A program that may want to end it asks with RankNamed.", returns = Ranked, example = crate::examples::rank)]
    Rank { ask: Ask, wait: Option<u64> },
    #[tool_op(description = "The node an ask names answers it whole, or fails it.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer } = 2,
    #[tool_op(description = "rank's own scheduled run alone: an ask whose program named a wait and that is unanswered when it runs out expires, refusing its program.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "Anyone adds a ranker to a node rank is placed on, or adds one they added again, which replaces it and may move it to another node: its name, the jev url it calls (one of the endpoints rank's params name, or jev's own https://api.typesafe.ai/v1/systemone on a network whose rank states no params), the model it asks and its key sealed to the node's key. What is sealed is the JSON {ranker, owner, url, key}: the name and url of this op, the number of the account sending it, and the key. The node refuses a seal that names another ranker, account or url, so bytes copied from someone else's ranker add nothing. It is picked once the node says it ready.", example = crate::examples::add)]
    Add {
        node: Vec<u8>,
        name: String,
        url: String,
        model: String,
        sealed: Vec<u8>,
    },
    #[tool_op(description = "Remove a ranker: the account that added it alone.", example = crate::examples::remove)]
    Remove { name: String },
    #[tool_op(description = "The node a ranker is on, with its own key, says what became of the seal it opened, named by its sha256: ready once it opened and names this ranker, its owner and its url, failed with why it did not. A seal added again since is said of again.", example = crate::examples::ranker)]
    Ranker {
        name: String,
        seal: [u8; 32],
        state: State,
    },
    #[tool_op(description = "Retired, always refused: rank passes over no node, so none says it serves again.", example = crate::examples::serving)]
    Serving,
    #[tool_op(description = "Anyone moves up to limit of the per-node offers kept before the one network pool into it: each ranker ready, added by the node's owner that offered it; an offer whose node changed owner since is dropped. Run it again until it says none are left.", example = crate::examples::migrate)]
    Migrate { limit: u64 },
    #[tool_op(description = "The node an ask names says jev refused its ranker's key, in jev's words: the ranker fails, and the ask goes to the next ready ranker's node, or fails when none is ready.", example = crate::examples::refused)]
    Refused { id: u64, why: String },
    #[tool_op(description = "halo has the scheduler run it on rank when a node stops running it or takes less of its work (rank named it with Hear), and anyone may send it, once a node holds rank's placement no more: up to limit of the asks named to it go to the next ready ranker's node, or end refused queue_node_lost when none is ready. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 },
    #[tool_op(description = "Anyone: rank names Lost to halo as the op it hears each node that stops running it by. rank's placed code sends it when it loads and halo names no such op for rank yet.", example = crate::examples::hear)]
    Hear,
    #[tool_op(description = "Rank, under a name the asking program chooses and ends the ask by with Withdraw while its node has not answered.", returns = Ranked, example = crate::examples::rank_named)]
    RankNamed {
        ask: Ask,
        name: Vec<u8>,
        wait: Option<u64>,
    },
    #[tool_op(description = "The program that asked with RankNamed ends the ask, whether or not its node still answers: the run that waits on it is answered queue_withdrawn, and what its node sends later is refused. Refused when no open ask of that program, or more than one, has the name.", example = crate::examples::withdraw)]
    Withdraw { name: Vec<u8> },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[tool_query(description = "The asks named to a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    #[ask(Reply::Pending(PageResponse<Row>))]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "An ask still open, or null.", example = crate::examples::request)]
    #[ask(Reply::Request(Option<Row>))]
    Request { id: u64 },
    #[tool_query(description = "Every ranker of the pool, by name: its node, url, model, the account that added it and whether it waits for its node, is ready or failed; one whose node rank is placed on no longer reads failed, and as its node last said it once rank is placed there again; a page at a time.", example = crate::examples::pool)]
    #[ask(Reply::Pool(PageResponse<Pooled>))]
    Pool { page: PageRequest } = 4,
    #[tool_query(description = "The rankers one node holds, as Pool says them, a page at a time.", example = crate::examples::node)]
    #[ask(Reply::Node(PageResponse<Pooled>))]
    Node { node: Vec<u8>, page: PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Pool(PageResponse<Pooled>) = 4,
    Node(PageResponse<Pooled>),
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
