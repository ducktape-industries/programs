//! The compute extension's ops: a node owner's offer of confined runs and how many its slot runs at
//! once, a run compute hands to a node with room, and the kept ends its placements send back.
//! `body` is what a run runs and `told` what it tells its caller: each has its one type there.
mod asks;
mod body;
mod examples;
#[cfg(test)]
mod tests;
mod told;

pub use abi::role::halo::http::Response;
use abi::{BlobId, ProgramId};
pub use body::{
    Body, Cache, File, Forge, Id, Input, Keep, Outputs, Source, Target, goes_ahead, label_of,
    toolchain_of,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use halo_queue::{Call, Delivery, End, Event, Queued, Row, Terms, stream};
use identity_contract::AccountNumber;
use serde::{Deserialize, Serialize};
pub use store::{PageRequest, PageResponse};
pub use told::{Accepted, Alive, Ended, KeptAt, Logged, Note, Put, Refused, Requeued, Told, named};

pub const PROGRAM: &str = "ducktape-industries/compute";
pub const AT_ONCE: u32 = 8;
pub const TAKES_CHECKS: [u8; 1] = [21];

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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Migrating {
    Offers { after: Option<Vec<u8>> },
    Runs { after: Option<u64> },
    Unreported,
    Waiting { after: Option<u64> },
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub account: AccountNumber,
    pub body: Vec<u8>,
    pub want: Want,
    pub every: u64,
    pub keep: String,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "lowercase")]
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
    "The network's build and test machines: run a finite build or test, confined, on a node that offers its toolchain, with its log and outputs kept in files. Use it whenever code has to be compiled or tested, including building a program's wasm to deploy it. An agent asks for a run through a tool file whose last step says `compute = {}`, as harness's guide shows under `### Running on a compute machine`. A computer can run them only where halo's Hosting of its key answers `process` in `takes`: in `allowed` alone it is what its owner would let it do and the computer itself cannot. Ask that before saying that one can, or only has to be set up. A computer already in halo's list is lent for builds with ops alone, nothing typed on it and no shell: compute placed on it in halo by the validators' vote, so that it takes everyone's builds (placed by its owner, it takes the owner's alone), then its owner's Offer here and AtOnce for how many at a time, each asked of whoever may send it (this program's guide, `## Attach a computer`). Confined runs on the nodes whose owners offer them: compute hands each run to the offering node whose compute slot's terms take its want, whose offer holds the toolchain its body names and which holds fewer runs than its slot runs at once (8 unless its owner sends AtOnce with another number), the one with the most places free, or keeps it queued until such a node has room (a run naming a toolchain no node's offer holds is refused at once), where a freed place goes to the account holding the fewest of that node's places and to that account's runs whose body says `ahead` first, then its oldest, where a run ahead counts only its account's other runs ahead there and an ordinary one counts them all; the node starts every run it is handed at once; compute streams its notes to its caller, has its log and out committed to files where it keeps to, and ends passed, failed, errored or cancelled."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "The node's owner offers its confined runs: the paths a run may read, the toolchains it holds and the ports a run may connect to beside its own node, which it reaches whatever they are; no offer withdraws it. How many runs the computer takes at a time is AtOnce's to say, and whose runs it takes is its slot's in halo: everyone's where the validators' vote placed compute, its owner's alone where the owner did.", example = crate::examples::offer)]
    Offer { node: Vec<u8>, offer: Option<Offer> } = 0,
    #[tool_op(ends = at_once, description = "Use it to build or test code, or to build a program's wasm before deploying it; a script or an inspection goes to workspace instead. From a program, as a call it awaits: an agent asks through a tool file whose last step says `compute = {}` (harness's guide, `### Running on a compute machine`), and its own Run is refused. Ask for one confined run, as the sender's account (a program asking as no account runs it as its own): its body as JSON ({command: [text], toolchain?, env?: {name: text}, workdir?, inputs?: [{path, and one of forge: {repo, commit, depth?, target?}, files: {path, snapshot?} (a file or a whole folder, read as the run is asked) or blob}], keep?: {outputs?: files or blobs, kind?}, cache?: {line, writes}, label?, ahead?: true, for a run others wait for, to go before its account's other queued runs and to count, when a place frees, only the places its account's other runs ahead hold, where an ordinary run counts them all}: a field compute does not know is refused by its name, and it asks for no cores, its node decides what it holds), the want (labels) the terms of its node's compute slot must take, a beat compute no longer reads (every: its node says what became of a run, not that it is still running), the absolute files folder its log and out are committed under (keep: nothing outside it, and only where its account may write or the folder's write list names compute; an output put as a blob is held while that folder stands, and removing the folder lets it go), the tag its events are delivered to the caller under (a caller that refuses the first is refused the run; one it refuses later is passed over, and the run goes on and ends all the same), a wait compute no longer reads (a run handed to a node ends only by what that node sends, or is queued again once the node holds compute's placement no more), and how many blocks it may wait queued while no node takes it (none: until compute hands it to a node or it is cancelled). A run naming a toolchain no node's offer holds, or a file files does not hold, is refused at once, saying so. Once compute takes the run, before it hands it to a node, it tells the caller a `note` whose `accepted` names the run's id, by which the caller cancels it, and whose line says why where no computer offered takes the run as things stand: it waits until one does. The call answers when the run ends.", example = crate::examples::run)]
    Run {
        body: Vec<u8>,
        want: Want,
        every: u64,
        keep: String,
        deliver: Vec<u8>,
        wait: Option<u64>,
        unclaimed: Option<u64>,
    } = 1,
    #[tool_op(ends = at_once, description = "The run's account or the program that asked it ends it cancelled, at once, whether it waits or its node answers no more: its asker hears so and its place is free. A node that runs it stops it then, launched or not, and nothing it wrote is kept.", example = crate::examples::cancel)]
    Cancel { id: u64 } = 2,
    #[tool_op(ends = at_once, description = "The node running a run sends its notes, delivered to the caller in order.", example = crate::examples::events)]
    Events(Vec<Event>) = 4,
    #[tool_op(ends = at_once, description = "Refused: it says no file's mode, and a node says how a run ended with KeptFiles.", example = crate::examples::kept)]
    Kept { id: u64, events: u64, kept: Kept } = 5,
    #[tool_op(ends = at_once, description = "The node running a run ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End } = 6,
    #[tool_op(ends = at_once, description = "compute's own scheduled run alone: a run queued past the blocks its asker let it wait unclaimed expires, refusing its caller; a run handed to a node never expires, and an expiry booked for one before that only comes off.", example = crate::examples::expire)]
    Expire { id: u64 } = 7,
    #[tool_op(ends = at_once, description = "The node a run is assigned to lost it, as when its halo restarted while the run ran (compute's new code takes up the runs its halo still holds): compute tells its caller a `note` whose `requeued` names the node and why, and hands the run again under its id as it hands a new run, and it runs from its start.", example = crate::examples::requeue)]
    Requeue { id: u64, why: String } = 9,
    #[tool_op(ends = at_once, description = "Anyone: move up to limit offers kept in the shape before wants named labels alone into the offers compute reads, then recode such runs, then drop the start reports nodes sent while a node claimed again once it reported on its runs, then index the runs still queued by their kind (account, labels and toolchain), then end the runs cancelled while a cancelled run waited for its node, and answer where to go on (null once none is left). An old run whose want named owners keeps its labels alone.", returns = Option<Migrating>, example = crate::examples::migrate)]
    Migrate { rows: Migrating, limit: u32 } = 10,
    #[tool_op(ends = at_once, description = "halo has the scheduler run it on compute when a node stops running it or takes less of its work (compute named it with Hear), and anyone may send it, once a node holds compute's placement no more: up to limit of the runs handed to it are handed again under their ids as a new run is, each telling its caller a `note` whose `requeued` names the node and why. Answers Back with whether more of its runs are left, which a scheduled run books itself again for in the next block, or Placed, doing nothing, while the node still holds the placement.", returns = LostRuns, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 13,
    #[tool_op(ends = at_once, description = "The node running a run says how it ended and what it kept, each file with whether the run left it executable: compute commits the log and out to files under the folder the run's asker named, where that account may write or the folder's write list names compute, each file executable where the run left it so, tells the caller its end and ends its stream.", example = crate::examples::kept_files)]
    KeptFiles {
        id: u64,
        events: u64,
        kept: KeptFiles,
    } = 14,
    #[tool_op(ends = at_once, description = "The node's owner says how many runs its compute slot runs at once, or with none goes back to compute's default of 8; compute then hands the node queued runs it takes while it has room, as Fill does. With 0 the node is handed nothing more and what it runs goes on to its end, which is how to empty a computer before it restarts: withdrawing its offer would leave runs that only it takes with nobody to wait for.", example = crate::examples::at_once)]
    AtOnce { node: Vec<u8>, runs: Option<u32> } = 17,
    #[tool_op(ends = at_once, description = "Anyone: compute hands the node queued runs its offer and its slot's terms take, until it holds as many as its slot runs at once: each place goes to the account holding the fewest of the node's places, the one waiting longest when several hold as few, and to that account's runs whose body says `ahead` first, then its oldest; a run ahead counts only its account's other runs ahead there, an ordinary one counts them all. compute's placed code sends it whenever it reads its slot's terms, since neither a placement nor its terms reach compute as an op.", example = crate::examples::fill)]
    Fill { node: Vec<u8> } = 18,
    #[tool_op(ends = at_once, description = "Anyone: compute names Lost to halo as the op it hears each node that stops running it by. compute's placed code sends it when it loads and halo names no such op for compute yet.", example = crate::examples::hear)]
    Hear = 19,
    #[tool_op(ends = at_once, description = "A node, with its own key, says that a cancelled run it was handed is stopped or never started there: the row that asks the node to stop it goes. assigned is the block the run was handed to it at.", example = crate::examples::stopped)]
    Stopped { id: u64, assigned: u64 } = 20,
    #[tool_op(ends = at_once, description = "A CI program asks compute to run one of its checks, by its own contract for a runner: compute runs the check it is offered as one run of that program's, claims it naming the run's duck:// address once a node has the run, says how it ended, whatever ended it, with its log and outputs, and answers the call when the run ends; it cancels the run of a check withdrawn, claimed or not. Any other caller asks Run.", example = crate::examples::check)]
    Check(forge_ci_contract::runner::Asked) = 21,
    #[tool_op(
        ends = at_once,
        description = "The next page of what compute's rows from earlier builds need. An upgrade starts it and compute books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn = 22,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    Queued(Queued),
    Assigned { row: Row, stopping: bool },
    Handed { call: Call, stopping: bool },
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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Offer(Option<crate::Offer>))]
    #[tool_query(description = "A node's offer, or null.", example = crate::asks::offer)]
    Offer { node: Vec<u8> } = 0,
    #[ask(Reply::Offers(PageResponse<(Vec<u8>, crate::Offer)>))]
    #[tool_query(description = "Every node's offer by its key, a page at a time.", example = crate::asks::offers)]
    Offers { page: PageRequest } = 1,
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The runs handed to a node, before compute held handed runs with no expiry, that it has not ended, a page at a time; Handed answers every run handed to it.", example = crate::asks::pending)]
    Pending { node: Vec<u8>, page: PageRequest } = 3,
    #[ask(Reply::Run(Option<State>))]
    #[tool_query(description = "A run still open: queued, or handed to a node, with that node; null once it ended. stopping is never true: a cancelled run ends at once.", example = crate::asks::run)]
    Run { id: u64 } = 4,
    #[ask(Reply::Queued(PageResponse<crate::Queued>))]
    #[tool_query(description = "The runs waiting for a node with room whose slot takes them, oldest first, a page at a time.", example = crate::asks::queued)]
    Queued { page: PageRequest } = 5,
    #[ask(Reply::Terms(crate::Terms))]
    #[tool_query(description = "The terms the placement ACL or the vote rules on a node's compute slot: the labels a want names it by, whether it takes only a want naming one of them, and the accounts that may call it; none ruled reads as no labels, open to anyone.", example = crate::asks::terms)]
    Terms { node: Vec<u8> } = 6,
    #[ask(Reply::Handed(PageResponse<Call>))]
    #[tool_query(description = "The runs handed to a node that it has not ended, a page at a time.", example = crate::asks::handed)]
    Handed { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::AtOnce(u32))]
    #[tool_query(description = "How many runs a node's compute slot runs at once: what its owner said with AtOnce, else 8.", example = crate::asks::at_once)]
    AtOnce { node: Vec<u8> } = 10,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: run/<n> Comes until the run has ended and Came from then on. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::asks::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 11,
    #[ask(Reply::Glances(PageResponse<crate::Glance>))]
    #[tool_query(description = "The open runs in short, oldest first, a page at a time: with a node those handed to it, without one those that wait for a node. Each says its number, its account, what its asker called it, the labels and toolchain it wants, whether it goes ahead of its account's others, the folder it keeps to and since which block it waits or is with the node. Look at the line with this: Queued and Handed answer the same runs with everything they run, and Run answers one.", example = crate::asks::glances)]
    Glances {
        node: Option<Vec<u8>>,
        page: PageRequest,
    } = 12,
}

/// An open run in short: what tells it from the others in a line, without what it runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Glance {
    pub id: u64,
    pub requester: ProgramId,
    pub account: AccountNumber,
    pub label: Option<String>,
    pub labels: Vec<String>,
    pub toolchain: Option<String>,
    pub ahead: bool,
    pub keep: String,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Offer(Option<Offer>) = 0,
    Offers(PageResponse<(Vec<u8>, Offer)>) = 1,
    Pending(PageResponse<Row>) = 3,
    Run(Option<State>) = 4,
    Queued(PageResponse<Queued>) = 5,
    Terms(Terms) = 6,
    Handed(PageResponse<Call>) = 8,
    AtOnce(u32) = 10,
    LinkEnds(::store::ends::Endings) = 11,
    Glances(PageResponse<Glance>) = 12,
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
