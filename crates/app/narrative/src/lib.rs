//! The `narrative` program: each agent's memory as a narrative graph (crates/vendor/narrative),
//! harvested from a conversation's frames as harness tells they settled (`Settled`), and read
//! through `Search` and `Open`.
mod asking;
mod graph;
mod harvest;
mod program;
mod read;
#[cfg(test)]
mod tests;

pub use program::Narrative;

use ::program::BlobId;
use abi::role::identity::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "narrative";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Each agent's memory as a narrative graph: a registry of entities and states, a profile of dispositions, an episode stream and standing rules, harvested by the agent's own model from what people tell it and what it answers, and read a node at a time with Search and Open."
)]
pub enum Op {
    #[tool_op(
        description = "A conversation's frames settled, as it compacted or closed (harness SetExtensions names this op's tag, 0): narrative reads a page of them from where it last read, never past what the conversation's own harness row settled, and books itself again while frames are left. A page a person posted in queues one harvest of the agent's graph: the people's posts, with the agent's public words (its text and chat_post texts), and starts the graph's work. Anyone may: what settled is harness's to say, so an early or repeated one reads nothing new."
    )]
    Settled(harness::Settled),
    #[tool_op(
        description = "Run the next queued job of an agent's graph, a harvest or a consolidation step, unless a job of that graph is still waiting on its model. Anyone may; narrative books it itself while a graph's queue is not empty."
    )]
    Work { agent: AccountNumber },
}

pub fn settled_as() -> Vec<u8> {
    vec![0]
}

/// A job of one agent's graph, in the order it was queued.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Job {
    pub thread: u64,
    pub work: Work,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Work {
    /// The frames `from..upto` of a conversation: what people posted in them, and the agent's
    /// public words.
    Harvest {
        from: u64,
        upto: u64,
        heard: String,
        said: String,
    },
    /// One automatic consolidation step after a harvest.
    Consolidate,
}

/// The job of a graph waiting on its model, and the last block its request may answer in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Busy {
    pub job: u64,
    pub until: u64,
}

/// How one job of a graph ended.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Receipt {
    pub job: u64,
    pub thread: u64,
    pub frames: Option<(u64, u64)>,
    pub height: u64,
    pub asked: Option<Asked>,
    pub outcome: Outcome,
}

/// The model a job asked, and the id of each request body it sent, one a round: a body is let go
/// once answered, so its id matches egress's record of the request, not a blob to fetch.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub service: String,
    pub model: String,
    pub sent: Vec<BlobId>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Outcome {
    /// The answer applied: the library's trace of each change.
    Applied { traces: Vec<String> },
    /// Nothing was due, so nothing was asked.
    Nothing,
    /// The graph is as it was, and why.
    Failed { why: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Found {
    pub distillants: Vec<FoundDistillant>,
    pub episodes: Vec<EpisodeLine>,
    pub next: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FoundDistillant {
    pub id: String,
    pub headline: String,
    pub leaves: Vec<LeafLine>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LeafLine {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub noted: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EpisodeLine {
    pub id: String,
    pub text: String,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opened {
    pub id: String,
    pub headline: String,
    pub parents: Vec<String>,
    pub entries: Vec<Entry>,
    pub events: Vec<EpisodeLine>,
    pub next: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Entry {
    Leaf(LeafLine),
    Child { id: String, headline: String },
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
#[ask(Narrative)]
pub enum Query {
    #[ask(Reply::Found(Found))]
    #[tool_query(
        description = "Search an agent's memory for what text is about: the distillants whose words the text names, each with its leaves best answering the text (id, kind, text, the second it was noted), and the recent episodes there. limit leaves a page (12 if omitted, the library's leaf budget); next is the after of the page after."
    )]
    Search {
        agent: AccountNumber,
        text: String,
        limit: Option<u64>,
        after: Option<u64>,
    },
    #[ask(Reply::Opened(Option<Opened>))]
    #[tool_query(
        description = "Open one node of an agent's memory by id: its headline, parents, a page of its leaves (strongest first) then its children, and its recent episodes. id \"\" opens the roots (the registry's crowns, character, the profile's apex, and rules); \"rules\" opens the standing instructions. limit entries a page (12 if omitted); null for no such node."
    )]
    Open {
        agent: AccountNumber,
        id: String,
        limit: Option<u64>,
        after: Option<u64>,
    },
    #[ask(Reply::Receipts(PageResponse<Receipt>))]
    #[tool_query(
        description = "How each job of an agent's graph ended, oldest first, a page at a time: the frames it harvested, the model it asked and the id of each request body it sent, and the changes applied or why none were."
    )]
    Receipts {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Queued(PageResponse<Job>))]
    #[tool_query(
        description = "The jobs an agent's graph has queued, oldest first, a page at a time, and none while it waits on none."
    )]
    Queued {
        agent: AccountNumber,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Found(Found),
    Opened(Option<Opened>),
    Receipts(PageResponse<Receipt>),
    Queued(PageResponse<Job>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Settled(settled) => (
            format!("Read the settled frames of conversation {}", settled.thread),
            vec![field("thread", Value::count(settled.thread))],
        ),
        Op::Work { agent } => (
            format!("Run the next job of account {agent}'s memory"),
            vec![field("agent", Value::count(*agent))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(describe::variants::<Op>(), ["Settled", "Work"]);
}

#[test]
fn query_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        ["Search", "Open", "Receipts", "Queued"]
    );
}

#[test]
fn settled_is_the_tag_harness_is_given() {
    let settled = Op::Settled(harness::Settled { thread: 1 });
    assert_eq!(abi::encode(&settled)[..1], settled_as());
}
