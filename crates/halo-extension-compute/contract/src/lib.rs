//! The compute extension's ops: a node owner's offer of confined runs, a run compute hands to the
//! covering offers in turn, and the beats and kept ends its placements send back. A run streams `alive` beats
//! and `note` lines, and however it ends, an `ended` or `refused` event comes before its answer.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

pub use abi::role::halo::http::Response;
pub use halo_queue::{Call, DEFAULT_WAIT, Delivery, End, Event, Queued, Row};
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
/// names compute, once the slot of the node it was handed to carries them.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub trusted: Vec<String>,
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

impl From<Kept> for KeptFiles {
    fn from(kept: Kept) -> Self {
        let files = kept.changes.into_iter().map(|chunks| KeptFile {
            path: chunks.path,
            size: chunks.size,
            chunks: chunks.chunks,
            exec: false,
        });
        KeptFiles {
            outcome: kept.outcome,
            exit_code: kept.exit_code,
            line: kept.line,
            tail: kept.tail,
            files: files.collect(),
            outputs: kept.outputs,
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Confined runs on the nodes whose owners offer them: compute hands each run to the next offering node in turn whose compute slot's terms take its want and whose offer holds the toolchain its body names (it waits queued while none does; a run naming a toolchain no node's offer holds is refused at once), streams its beats to its caller, has its log and out committed to files where it keeps to, and ends passed, failed, errored or cancelled."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "The node's owner offers its confined runs: the paths a run may read, the toolchains it holds and the ports a run may connect to; no offer withdraws it.", example = crate::examples::offer)]
    Offer { node: Vec<u8>, offer: Option<Offer> } = 0,
    #[tool_op(description = "Ask for one confined run, as the sender's account (a program asking as no account runs it as its own): its body (toolchain, command, env, inputs, outputs; it asks for no cores, its node decides what it holds), the want (labels) the terms of its node's compute slot must take, how many milliseconds apart it beats, the absolute files folder its log and out are committed under (keep: nothing outside it, and only where its account may write), the tag its events are delivered to the caller under, a wait compute no longer reads (a run handed to a node ends only by what that node sends, or is queued again once the node holds compute's placement no more), and how many blocks it may wait queued while no node takes it (none: until compute hands it to one or it is cancelled). A run naming a toolchain no node's offer holds is refused at once, saying so. The call answers when the run ends.", example = crate::examples::run)]
    Run {
        body: Vec<u8>,
        want: Want,
        every: u64,
        keep: String,
        deliver: Vec<u8>,
        wait: Option<u64>,
        unclaimed: Option<u64>,
    } = 1,
    #[tool_op(description = "The run's account or the program that asked it stops it: a queued run is withdrawn, one handed to a node stops at its next beat and ends cancelled.", example = crate::examples::cancel)]
    Cancel { id: u64 } = 2,
    #[tool_op(description = "The node running a run sends its beats and notes, delivered to the caller in order.", example = crate::examples::events)]
    Events(Vec<Event>) = 4,
    #[tool_op(description = "The node running a run says how it ended and what it kept: compute commits the log and out to files under the folder the run's asker named, where that account may write, or where the folder's list names compute and the run's want names a label compute's params trust, which the terms of the slot it was handed to carry, tells the caller its end and ends its stream. Every file it names is kept not executable: KeptFiles says each file's mode.", example = crate::examples::kept)]
    Kept { id: u64, events: u64, kept: Kept } = 5,
    #[tool_op(description = "The node running a run ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End } = 6,
    #[tool_op(description = "compute's own scheduled run alone: a run queued past the blocks its asker let it wait unclaimed expires, refusing its caller; a run handed to a node never expires, and an expiry booked for one before that only comes off.", example = crate::examples::expire)]
    Expire { id: u64 } = 7,
    #[tool_op(description = "The node a run is assigned to lost it, as when its halo restarted while the run ran: compute tells its caller a `note` whose `requeued` names the node and why, and hands the run, under its id, to the next node in turn whose slot takes it (queued while none does), which runs it from its start; a run being cancelled ends cut instead.", example = crate::examples::requeue)]
    Requeue { id: u64, why: String } = 9,
    #[tool_op(description = "Anyone: move up to limit offers kept in the shape before wants named labels alone into the offers compute reads, then recode such runs, and answer where to go on (null once none is left). An old run whose want named owners names compute's trusted labels.", returns = Option<Migrating>, example = crate::examples::migrate)]
    Migrate { rows: Migrating, limit: u32 } = 10,
    #[tool_op(description = "The node's owner names the folders the runs on its node may write beside each run's own tree (as a macOS user's temp folder, which Xcode's tools write whatever TMPDIR says); an empty list writes none. Withdrawing the offer clears it.", example = crate::examples::writes)]
    Writes { node: Vec<u8>, write: Vec<String> } = 12,
    #[tool_op(description = "Anyone: hand a page of the queued runs, oldest first, each to the next offering node in turn whose compute slot's terms take it, and answer where the next page starts (null once none is left); a run no node takes stays queued. A placed node sends it as its compute slot loads.", returns = Option<Vec<u8>>, example = crate::examples::hand_out)]
    HandOut { page: PageRequest } = 11,
    #[tool_op(description = "Anyone, once a node holds compute's placement no more (compute's placed nodes send it when they hear the placement go): up to limit of the runs handed to it go back, under their ids, to the next node in turn whose slot takes them (queued while none does), each telling its caller a `note` whose `requeued` names the node and why; a run being cancelled ends cut instead. Answers Back with whether more of its runs are left, or Placed, doing nothing, while the node still holds the placement.", returns = LostRuns, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 13,
    #[tool_op(description = "The node running a run says how it ended and what it kept, each file with whether the run left it executable: compute keeps it as it keeps Kept, under the same folder and write lists, each file executable where the run left it so, tells the caller its end and ends its stream.", example = crate::examples::kept_files)]
    KeptFiles {
        id: u64,
        events: u64,
        kept: KeptFiles,
    } = 14,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersWrites {
    pub owner: AccountNumber,
    pub write: Vec<String>,
}
