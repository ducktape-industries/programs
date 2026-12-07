//! The compute extension's ops: a node owner's offer of confined runs, a run compute hands to the
//! covering offers in turn, and the beats and kept ends its placements send back. A run streams `alive` beats
//! and `note` lines, and however it ends, an `ended` or `refused` event comes before its answer.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

pub use abi::role::halo::http::Response;
pub use halo_queue::{DEFAULT_WAIT, Delivery, End, Event, Queued, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "compute";
pub const PACKS: &str = "/shared/compute/packs";

const EVENT_STREAM: &str = "text/event-stream";

pub fn event(name: &str, data: &str) -> Vec<u8> {
    format!("event: {name}\ndata: {data}\n").into_bytes()
}

pub fn stream_end() -> Vec<u8> {
    abi::encode(&Response {
        status: 200,
        headers: vec![("content-type".to_owned(), EVENT_STREAM.to_owned())],
        body: Vec::new(),
    })
}

/// compute's params: the labels a run's want names for compute to keep it where a folder's list
/// names compute, once the slot that claimed it carries them.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub trusted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offer {
    pub read: Vec<String>,
    pub toolchains: Vec<(String, String)>,
    pub connect: Option<Vec<u16>>,
    pub cache_bound: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Want {
    pub labels: Vec<String>,
}

/// Where a Migrate goes on: the offers after a node's key, then the runs after an id.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Migrating {
    Offers { after: Option<Vec<u8>> },
    Runs { after: Option<u64> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub account: AccountNumber,
    pub body: Vec<u8>,
    pub want: Want,
    pub every: u64,
    pub keep: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Outcome {
    Passed,
    Failed,
    Errored,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Chunks {
    pub path: String,
    pub size: u64,
    pub chunks: Vec<BlobId>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Output {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub outcome: Outcome,
    pub exit_code: Option<i32>,
    pub line: String,
    pub tail: String,
    pub changes: Vec<Chunks>,
    pub outputs: Vec<Output>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Confined runs on the nodes whose owners offer them: compute hands each run to the next offering node in turn whose compute slot's terms take its want and whose offer holds the toolchain its body names (it waits queued while none does), streams its beats to its caller, has its log and out committed to files where it keeps to, and ends passed, failed, errored or cancelled."
)]
pub enum Op {
    #[tool_op(description = "The node's owner offers its confined runs: the paths a run may read, the toolchains it holds, the ports a run may connect to and its cache bound; no offer withdraws it.", example = crate::examples::offer)]
    Offer { node: Vec<u8>, offer: Option<Offer> },
    #[tool_op(description = "Ask for one confined run, as the sender's account (a program asking as no account runs it as its own): its body (toolchain, command, env, inputs, outputs; it asks for no cores, its node decides what it holds), the want (labels) the terms of its node's compute slot must take, how many milliseconds apart it beats, the absolute files folder its log and out are committed under (keep: nothing outside it, and only where its account may write), the tag its events are delivered to the caller under, how many blocks it may go unheard once handed to a node, and how many it may wait queued while no node takes it (none: until compute hands it to one or it is cancelled). The call answers when the run ends.", example = crate::examples::run)]
    Run {
        body: Vec<u8>,
        want: Want,
        every: u64,
        keep: String,
        deliver: Vec<u8>,
        wait: Option<u64>,
        unclaimed: Option<u64>,
    },
    #[tool_op(description = "The run's account or the program that asked it stops it: a queued run is withdrawn, a claimed one stops at its node's next beat and ends cancelled.", example = crate::examples::cancel)]
    Cancel { id: u64 },
    #[tool_op(description = "A placed node that offers runs and whose compute slot's terms take a queued run's want (every label it names, a reserved slot only a want naming some, and its account when the terms name callers) takes it out of turn; compute hands each run out in turn itself, and a run waits queued only while no node takes it.", example = crate::examples::claim)]
    Claim { id: u64 },
    #[tool_op(description = "The node running a run sends its beats and notes, delivered to the caller in order.", example = crate::examples::events)]
    Events(Vec<Event>),
    #[tool_op(description = "The node running a run says how it ended and what it kept: compute commits the log and out to files under the folder the run's asker named, where that account may write, or where the folder's list names compute and the run's want names a label compute's params trust, which the claiming slot's terms carry, tells the caller its end and ends its stream.", example = crate::examples::kept)]
    Kept { id: u64, events: u64, kept: Kept },
    #[tool_op(description = "The node running a run ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End },
    #[tool_op(description = "compute's own scheduled run alone: a claimed run unheard for its whole wait expires, refusing its caller.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "Refused: no node evicts a run.", example = crate::examples::evict)]
    Evict {
        id: u64,
        events: u64,
        peak: u64,
        tail: String,
    },
    #[tool_op(description = "The node a run is assigned to lost it, as when its halo restarted while the run ran: compute tells its caller a `note` whose `requeued` names the node and why, and hands the run, under its id, to the next node in turn whose slot takes it (queued while none does), which runs it from its start; a run being cancelled ends cut instead.", example = crate::examples::requeue)]
    Requeue { id: u64, why: String },
    #[tool_op(description = "Anyone: move up to limit offers kept in the shape before wants named labels alone into the offers compute reads, then recode such runs, and answer where to go on (null once none is left). An old run whose want named owners names compute's trusted labels.", returns = Option<Migrating>, example = crate::examples::migrate)]
    Migrate { rows: Migrating, limit: u32 },
    #[tool_op(description = "Anyone: hand a page of the queued runs, oldest first, each to the next offering node in turn whose compute slot's terms take it, and answer where the next page starts (null once none is left); a run no node takes stays queued. A placed node sends it as its compute slot loads.", returns = Option<Vec<u8>>, example = crate::examples::hand_out)]
    HandOut { page: PageRequest },
}
