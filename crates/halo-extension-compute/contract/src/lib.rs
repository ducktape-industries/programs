//! The compute extension's ops: a node owner's offer of confined runs, a run queued until a covering
//! node claims it, and the beats and kept ends its placements send back. A run streams `alive` beats
//! and `note` lines, and however it ends, an `ended` or `refused` event comes before its answer.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

pub use abi::role::halo::http::Response;
pub use halo_queue::{Call, DEFAULT_WAIT, Delivery, End, Event, Queued, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "ducktape-industries/compute";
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offer {
    pub read: Vec<String>,
    pub toolchains: Vec<(String, String)>,
    pub connect: Option<Vec<u16>>,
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum LostRuns {
    Placed,
    Back { left: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptFile {
    pub path: String,
    pub size: u64,
    pub chunks: Vec<BlobId>,
    pub exec: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptFiles {
    pub outcome: Outcome,
    pub exit_code: Option<i32>,
    pub line: String,
    pub tail: String,
    pub files: Vec<KeptFile>,
    pub outputs: Vec<Output>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Confined runs on the nodes whose owners offer them: each run waits in one queue until an offering node whose compute slot's terms take its want and whose offer holds the toolchain its body names claims it, which a node does only once it has reported on every run it holds (a run naming a toolchain no node's offer holds is refused at once); compute streams its beats to its caller, has its log and out committed to files where it keeps to, and ends passed, failed, errored or cancelled."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "The node's owner offers its confined runs: the paths a run may read, the toolchains it holds and the ports a run may connect to; no offer withdraws it.", example = crate::examples::offer)]
    Offer { node: Vec<u8>, offer: Option<Offer> } = 0,
    #[tool_op(description = "Ask for one confined run, as the sender's account (a program asking as no account runs it as its own): its body (toolchain, command, env, inputs, outputs; it asks for no cores, its node decides what it holds), the want (labels) the terms of its node's compute slot must take, how many milliseconds apart it beats, the absolute files folder its log and out are committed under (keep: nothing outside it, and only where its account may write or the folder's write list names compute), the tag its events are delivered to the caller under, a wait compute no longer reads (a run handed to a node ends only by what that node sends, or is queued again once the node holds compute's placement no more), and how many blocks it may wait queued while no node takes it (none: until a node claims it or it is cancelled). A run naming a toolchain no node's offer holds is refused at once, saying so. Once compute takes the run, before any node claims it, it tells the caller a `note` whose `accepted` names the run's id, by which the caller cancels it. The call answers when the run ends.", example = crate::examples::run)]
    Run {
        body: Vec<u8>,
        want: Want,
        every: u64,
        keep: String,
        deliver: Vec<u8>,
        wait: Option<u64>,
        unclaimed: Option<u64>,
    } = 1,
    #[tool_op(description = "The run's account or the program that asked it stops it: a queued run is withdrawn, and one handed to a node stops before it launches, or at its next beat once it runs, and ends cancelled.", example = crate::examples::cancel)]
    Cancel { id: u64 } = 2,
    #[tool_op(description = "The node running a run sends its beats and notes, delivered to the caller in order.", example = crate::examples::events)]
    Events(Vec<Event>) = 4,
    #[tool_op(description = "Refused: it says no file's mode, and a node says how a run ended with KeptFiles.", example = crate::examples::kept)]
    Kept { id: u64, events: u64, kept: Kept } = 5,
    #[tool_op(description = "The node running a run ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End } = 6,
    #[tool_op(description = "compute's own scheduled run alone: a run queued past the blocks its asker let it wait unclaimed expires, refusing its caller; a run handed to a node never expires, and an expiry booked for one before that only comes off.", example = crate::examples::expire)]
    Expire { id: u64 } = 7,
    #[tool_op(description = "The node a run is assigned to lost it, as when its halo restarted while the run ran (compute's new code takes up the runs its halo still holds): compute tells its caller a `note` whose `requeued` names the node and why, and puts the run back in the queue under its id, where a node that takes it claims it and runs it from its start; a run being cancelled ends cut instead.", example = crate::examples::requeue)]
    Requeue { id: u64, why: String } = 9,
    #[tool_op(description = "Anyone: move up to limit offers kept in the shape before wants named labels alone into the offers compute reads, then recode such runs, and answer where to go on (null once none is left); it also drops the hand-out turn compute kept before nodes claimed their runs. An old run whose want named owners keeps its labels alone.", returns = Option<Migrating>, example = crate::examples::migrate)]
    Migrate { rows: Migrating, limit: u32 } = 10,
    #[tool_op(description = "Anyone, once a node holds compute's placement no more (compute's placed nodes send it when they hear the placement go): up to limit of the runs handed to it go back in the queue under their ids, each telling its caller a `note` whose `requeued` names the node and why; a run being cancelled ends cut instead. Answers Back with whether more of its runs are left, or Placed, doing nothing, while the node still holds the placement.", returns = LostRuns, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 13,
    #[tool_op(description = "The node running a run says how it ended and what it kept, each file with whether the run left it executable: compute commits the log and out to files under the folder the run's asker named, where that account may write or the folder's write list names compute, each file executable where the run left it so, tells the caller its end and ends its stream.", example = crate::examples::kept_files)]
    KeptFiles {
        id: u64,
        events: u64,
        kept: KeptFiles,
    } = 14,
    #[tool_op(description = "A node compute is placed on whose owner offers it, by its own key: take the first of these queued runs (at most a page of ids) that its offer and its compute slot's terms take, and answer its id, or null when it takes none. While the node holds a run it has sent no event or end of yet, it takes none, so a node that stops working holds at most one run it never spoke of and the queue goes to the nodes that work. compute's Claimable names the runs a node takes now.", returns = Option<u64>, example = crate::examples::claim)]
    Claim { ids: Vec<u64> } = 15,
    #[tool_op(description = "The node a run is handed to, by its own key, says it took the run up, before the run's process speaks: compute lets that node claim its next run, as any event, end or requeue of the run from it does. A run that ended already is passed over.", example = crate::examples::reported)]
    Reported { id: u64 } = 16,
}
