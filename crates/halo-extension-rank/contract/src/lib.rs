//! The rank extension's words: a question over items, one pool of rankers any account adds to a node rank
//! runs on, the ask a node is handed and the items it scores. rank's params, where a network states
//! any, are its Config: the labels a slot carries to be asked, and every url a ranker may call.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use halo_queue::{Answer, Delivery, EXPIRED, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "ducktape-industries/rank";

pub const JEV_ENDPOINT: &str = "https://api.typesafe.ai/v1/systemone";

abi::words! {
    /// The protocol a ranker's service speaks.
    #[derive(Default)]
    pub enum Wire {
        #[default]
        Jev = 0,
    }
}

/// The params: the labels an ask wants of a node, and the addresses a ranker that speaks jev may
/// call. A wire added later brings its addresses in a field of its own at the end.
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

/// One of the many: its asker's key for it, what the answer calls it, and what is judged of it
/// beside that name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Candidate {
    pub key: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Search {
    pub question: String,
    pub limit: u32,
    pub ranker: Option<String>,
    pub items: Vec<Open<Candidate>>,
}

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Match {
    pub key: String,
    pub name: String,
    pub score: f64,
}

/// The matches, highest score first, of so many items.
#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Found {
    pub of: u64,
    pub found: Vec<Open<Match>>,
}

/// How a ranker is asked: the wire it speaks, where, for which model, and its key sealed to the
/// node that asks it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Service {
    pub wire: Wire,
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
    pub wire: Wire,
    pub url: String,
    pub model: String,
    pub owner: u64,
    pub state: State,
}

/// What a node is handed: the question, the items to judge and the ranker that judges them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub question: String,
    pub limit: u32,
    pub items: Vec<Candidate>,
    pub ranker: String,
    pub service: Service,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Picks the relevant few out of many: give it a question and items, and a model scores them. Use it to find related tasks, documents or messages without reading them all. Ranks items against a question from one network pool of rankers: any account, or a node an account claimed, adds a ranker (the wire its service speaks, one of the addresses rank's params name for that wire, a model and a key sealed to the node) to any node rank is placed on, that node says it ready once its key opens, and a program's ask that names no ranker goes to the node with the fewest asks open, of those that hold a ready ranker and whose rank slot's terms take the asker, and there to the node's first ready ranker by name; that node scores each item and answers the most relevant ones, and a ranker whose service refuses its key fails and its ask goes to the next ready one."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "The node an ask names answers it whole, or fails it.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer } = 2,
    #[tool_op(ends = at_once, description = "rank's own scheduled run alone: an ask whose program named a wait and that is unanswered when it runs out expires, refusing its program.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(ends = at_once, description = "Remove a ranker: the account that added it alone.", example = crate::examples::remove)]
    Remove { name: String } = 5,
    #[tool_op(ends = at_once, description = "The node a ranker is on, with its own key, says what became of the seal it opened, named by its sha256: ready once it opened and names this ranker, its owner and its url, failed with why it did not. A seal added again since is said of again.", example = crate::examples::ranker)]
    Ranker {
        name: String,
        seal: [u8; 32],
        state: State,
    },
    #[tool_op(ends = at_once, description = "The node an ask names says its ranker's service refused the ranker's key, in the service's words: the ranker fails, and the ask goes to the next ready ranker's node whose terms take the account that asked, or fails when none is ready; one that named its ranker fails, since no other scores it.", example = crate::examples::refused)]
    Refused { id: u64, why: String } = 9,
    #[tool_op(ends = at_once, description = "halo has the scheduler run it on rank when a node stops running it or takes less of its work (rank named it with Hear), and any account, or a node an account claimed, may send it, once a node holds rank's placement no more: up to limit of the asks named to it go to the next ready ranker's node whose terms take the account that asked, or end refused queue_node_lost when none is ready or the ask named its ranker. Of a computer off halo's list, the rankers sealed to it go too, which no other can open. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 },
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed: rank names Lost to halo as the op it hears each node that stops running it by. rank's placed code sends it when it loads and halo names no such op for rank yet.", example = crate::examples::hear)]
    Hear,
    #[tool_op(ends = at_once, description = "The program that asked with Find under a name ends the ask, whether or not its node still answers: the run that waits on it is answered queue_withdrawn, and what its node sends later is refused. Refused when no open ask of that program, or more than one, has the name.", example = crate::examples::withdraw)]
    Withdraw { name: Vec<u8> } = 13,
    #[tool_op(ends = at_once, description = "Ask for the items scored: an agent sends it with network_call or as a tool file's step, and hears the answer as the call's result; a program asks it as itself. The items are scored against the question by the ranker named, or, with none named, by the first ready ranker by name on the node with the fewest asks open that takes the ask (so a name alone puts no ranker ahead of one on another node). An item is a key of the asker's own, such as the resource's duck:// address, the name the answer calls it by, and the text judged beside that name. It answers the limit items scored highest, each by its key and name with its score from 0 to 1, and of how many. name is what the asking program ends the ask by with Withdraw while its node has not answered; null, it cannot. wait names a number of blocks after which the ask ends unanswered; null, it waits for its node.", returns = Open<Found>, example = crate::examples::find)]
    Find {
        ask: Open<Search>,
        name: Option<Vec<u8>>,
        wait: Option<u64>,
    },
    #[tool_op(ends = later, description = "Any account, or a node an account claimed, adds a ranker to a node rank is placed on, or adds one they added again, which replaces it and may move it to another node: its name and its service, that is the wire the service speaks (Jev), the address it is called at (one rank's params name for that wire, or jev's own https://api.typesafe.ai/v1/systemone on a network whose rank states no params), the model it is asked for and its key sealed to the node's key. What is sealed is the JSON {ranker, owner, url, key}: the name and url of this op, the number of the account sending it, and the key. The node refuses a seal that names another ranker, account or url, so bytes copied from someone else's ranker add nothing. It is picked once the node says it ready, which is this op's end; the node failing it, and the ranker added again or removed before that, end it too.", example = crate::examples::add)]
    AddRanker {
        node: Vec<u8>,
        name: String,
        service: Open<Service>,
    },
    #[tool_op(
        ends = at_once,
        description = "The next page of what rank's rows from earlier builds need. An upgrade starts it and rank books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed."
    )]
    CarryOn,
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
    #[tool_query(description = "The rankers of the pool, by name, or of one node where node names it: each one's node, the wire its service speaks, its url and model, the account that added it and whether it waits for its node, is ready or failed; one whose node rank is placed on no longer reads failed, and as its node last said it once rank is placed there again; a page at a time.", example = crate::examples::rankers)]
    #[ask(Reply::Rankers(PageResponse<Open<Pooled>>))]
    Rankers {
        node: Option<Vec<u8>>,
        page: PageRequest,
    } = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Rankers(PageResponse<Open<Pooled>>) = 6,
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
