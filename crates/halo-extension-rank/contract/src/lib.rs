//! The rank extension's words: a question over items, one pool of rankers any account adds to a node rank
//! runs on, the ask a node is handed and the items it scores. rank's params, where a network states
//! any, are its Config: the labels a slot carries to be asked, and every url a ranker may call.
#![allow(deprecated)]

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
    "Picks the few that matter out of many: hand Find a question and a list, such as ninety tasks or a year of threads, and a scoring model answers the best ones with a score, so you read those whole and not all of them. It works once somebody gave the network a ranker, which a new network has none of: Rankers lists them, and until one is ready judge the items yourself. A list of twenty titles you read sooner without it. What you hand it is public and goes to the service that scores. The guide has ## Pick the few that matter and ## Give the network a ranker."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "The node an ask was given to alone, by its key: the ask's whole answer, or why it failed.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer } = 2,
    #[tool_op(ends = at_once, description = "Sent by itself: rank's own scheduled run alone. An ask whose sender named a wait and that is unanswered when it runs out ends, refused to its sender.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(ends = at_once, description = "Take a ranker out of the pool: the account that added it alone.", example = crate::examples::remove)]
    Remove { name: String } = 5,
    #[tool_op(ends = at_once, description = "The node a ranker is on alone, by its key: what became of the seal it opened, named by its sha256. Ready once it opened and names this ranker, its owner and its url, failed with why it did not. A seal added again since is said of again.", example = crate::examples::ranker)]
    Ranker {
        name: String,
        seal: [u8; 32],
        state: State,
    },
    #[tool_op(ends = at_once, description = "The node an ask was given to alone, by its key: the ranker's service refused the ranker's key, in the service's words. The ranker fails, and the ask goes to the next ready ranker's node whose terms take the account that asked, or fails where none is ready; one that named its ranker fails, since no other scores it.", example = crate::examples::refused)]
    Refused { id: u64, why: String } = 9,
    #[tool_op(ends = at_once, description = "Sent by itself: once a node stopped running rank or took less of its work, rank goes through what it had been handed, a page a block. Any account, or a node an account claimed, may send it once a node holds rank's placement no more: at most limit of the asks named to it go to the next ready ranker's node whose terms take the account that asked, or end refused queue_node_lost where none is ready or the ask named its ranker. Of a computer off halo's list the rankers sealed to it go too, which no other can open. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 },
    #[deprecated(
        note = "send nothing: halo tells rank by itself of a computer that runs it no more or takes less of its work"
    )]
    #[tool_op(ends = at_once, description = "Does nothing. Code of rank on a computer from before halo told it of its computers sent this as it loaded.")]
    Hear,
    #[tool_op(ends = at_once, description = "For the program that asked with Find under a name alone: end that ask, whether or not its node still answers. The run that waits on it is answered queue_withdrawn, and what its node sends later is refused. An agent ends one of its own with harness's LetGo. Refused where no open ask of that program, or more than one, has the name.", example = crate::examples::withdraw)]
    Withdraw { name: Vec<u8> } = 13,
    #[tool_op(ends = at_once, description = "Have a list judged against a question: send it with network_call or as a tool file's step, and the answer comes back to you. An item is a key of your own, best the thing's duck:// link, the name the answer calls it by, and the text judged beside that name. It answers the limit items scored highest, each by key and name with its score from 0 to 1, and of how many. ranker names one to use; left out, any ready one that takes your account's asks judges. name is what a program ends the ask by with Withdraw; null, it cannot. wait names a number of blocks after which the ask ends unanswered; null, it waits for its node. The question and the items are public and go to the service that scores. Refused where no ranker is ready, the question or the list is empty, limit is 0, or two items have one key.", returns = Open<Found>, example = crate::examples::find)]
    Find {
        ask: Open<Search>,
        name: Option<Vec<u8>>,
        wait: Option<u64>,
    },
    #[tool_op(ends = later, description = "Give the network a ranker, or replace one you added, which may move it to another computer: its name, the computer rank runs on that is to hold its key, and its service, that is the wire it speaks (jev), the address it is called at (one rank's params name, https://api.typesafe.ai/v1/systemone where the network states none), the model asked for, and its key sealed to that computer. What is sealed is the JSON {ranker, owner, url, key}: the name and url of this op, the number of the account that sends it, and the key; the guide's ## Give the network a ranker has the command, and the key itself never stands in an op. The computer refuses a seal that names another ranker, account or url. The op ends as the computer says it ready, or failed and why, or as the ranker is added again or removed before that; Rankers says how it stands. Any account, or a node an account claimed; a name another account added is refused.", example = crate::examples::add)]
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
    #[tool_query(description = "The asks named to a node and not answered yet, a page at a time: what its placed code answers.", example = crate::examples::pending)]
    #[ask(Reply::Pending(PageResponse<Row>))]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "One ask still open, by its number, or null once it is over.", example = crate::examples::request)]
    #[ask(Reply::Request(Option<Row>))]
    Request { id: u64 },
    #[tool_query(description = "The scoring models this network has, by name, or those of one computer where node names it: each one's computer, address and model, the account that added it, and whether it waits for its computer, is ready or failed and why. One whose computer runs rank no more reads failed. Empty on a new network. A page at a time.", example = crate::examples::rankers)]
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
