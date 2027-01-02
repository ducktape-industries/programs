//! The compute extension's ops: a node owner's offer of confined runs, how many its slot runs at once
//! and how many of those places it keeps for runs that go first, a run compute hands to a node with
//! room, and the kept ends its placements send back.
//! What a run does and what it tells its caller are the `runner` trait's words, by which it is asked.
// describe's derive names every variant, those marked deprecated too
#![allow(deprecated)]
mod asks;
mod check;
mod examples;
pub mod reads;
#[cfg(test)]
mod tests;
mod used;

use abi::open::Open;
pub use abi::role::halo::http::Response;
use abi::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use check::Asked;
pub use halo_queue::{Call, Delivery, End, Event, Queued, Terms, stream};
use identity_role::AccountNumber;
pub use reads::{Body, Reads};
pub use runner_trait::{
    Accepted, Alive, Cache, Ended, File, Forge, Id, Input, Job, Keep, KeptAt, Logged, Note,
    Outcome, Outputs, Put, Refused, Requeued, Source, Target, Told, Turn, label_of, toolchain_of,
    turn_of,
};
pub use store::{PageRequest, PageResponse};
pub use used::{ComputerUse, ENDED_KEPT, EndedRun, InUse, RunInUse, RunUse, TOLD_EVERY};

pub const PROGRAM: &str = "ducktape-industries/compute";
pub const AT_ONCE: u32 = 8;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offer {
    pub read: Vec<String>,
    pub toolchains: Vec<(String, String)>,
    pub connect: Option<Vec<u16>>,
}

impl Offer {
    pub fn plain() -> Offer {
        Offer {
            read: Vec::new(),
            toolchains: Vec::new(),
            connect: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Want {
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub account: AccountNumber,
    pub body: Vec<u8>,
    pub want: Want,
    pub every: u64,
    pub keep: String,
}

pub fn named(id: u64, run: &Run) -> String {
    let called = label_of(&run.body).unwrap_or_else(|| run.keep.clone());
    format!("run {id} ({called})")
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Output {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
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
    "Builds and test runs on the network's own computers: one command with its inputs, run confined, its log and what it made kept in files for everybody. Reach for it when somebody asks whether code builds or its tests pass, wants a program's wasm or a release built, or offers a computer for that work. You ask with a tool file whose last step says compute = {}, or with network_call and an empty deliver, and hear the end by itself. A new network has no computer that takes runs until one is lent; Offers lists those that do, and what each builds with. Not here: a script, an inspection or your own files on a computer are workspace's, checks that run on every push are forge-ci's, and what a computer can do at all is halo's (Does). The guide has ## Ask for a run and ## Attach a computer."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "A computer's owner alone: say whole what a run finds there. toolchains names each a run may ask for and the folder it lies in; read is the folders a run may read, empty for the system's own, which are named with the others where you add some; connect is the TCP ports a run may reach on any host beside its own node, empty for none. Each folder it names, the system's own where it names those too, is one the owner gave compute itself there: one they did not is refused with halo's place_within that gives it, to be sent before this op in the same request. A computer whose owner said nothing takes the runs that need none of these. null withdraws the computer: it is handed nothing until its owner offers again or compute is placed on it anew. How many runs it takes at a time is AtOnce's to say, and whose runs it takes its halo slot's: everybody's where the validators' vote placed compute, the named accounts' where the owner did.", example = crate::examples::offer)]
    Offer { node: Vec<u8>, offer: Option<Offer> } = 0,
    #[tool_op(ends = at_once, description = "Run one command confined, on a computer that has room. With network_call you ask for one with an empty deliver, which harness, or connect for a product that works from outside, asks for you. To hear of a run on the way, an agent keeps a tool file whose last step says `compute = {}`, which the guide's ## Ask for a run shows whole. An account's own Run that names a deliver, or that it signs itself, is refused, with such a file written out. From a program it is a call it awaits, for the account it acts for, or its own where it acts for none. body is the run as JSON, in the words the guide's ## What a run may say lists; a word compute does not know is refused by its name. want is the labels the terms of a computer's compute slot must carry. keep is the absolute files folder the log and outputs are committed under: nothing outside it. compute itself writes them, whoever asked, so a guarded folder's write list must name compute. A run that left many files writes them in parts. If its folder changes between parts, files refuses a write or the run is cancelled, no more go in and what went in stays. deliver is the tag its events are handed to the caller under, and a caller that refuses the first is refused the run. unclaimed is how many blocks it may wait while no computer takes it, null until one does or it is cancelled. every and wait are read no longer. Refused at once for a toolchain no computer offers, for a file files does not hold and for a body no computer could start, such as a forge input whose commit is a branch's name and no full id. Once it is taken, a note whose accepted names the run's id says why it waits where no computer takes it as things stand. The call answers when the run ends. A caller that gives an empty deliver is told nothing on the way, and the call then answers how the run ended, a JSON body: its number (run), outcome, exit_code, a line that says it, the tail of its log, the folder and snapshot its files were kept at and the outputs it put as blobs.", returns = ::program::schema::HttpResponse, example = crate::examples::run)]
    Run {
        body: Vec<u8>,
        want: Want,
        every: u64,
        keep: String,
        deliver: Vec<u8>,
        wait: Option<u64>,
        unclaimed: Option<u64>,
    } = 1,
    #[tool_op(ends = at_once, description = "End a run now, by its number, whether it waits, runs, or its computer answers no more: the account it is for, or the program that asked it. Its asker hears cancelled, its place is free, and nothing it wrote is kept, but for what its computer put in its folder already where it left many files, which stays and the announced end says.", example = crate::examples::cancel)]
    Cancel { id: u64 } = 2,
    #[tool_op(ends = at_once, description = "A computer's node alone, for a run handed to it: the run's notes, delivered to its caller in order.", example = crate::examples::events)]
    Events(Vec<Event>) = 4,
    #[tool_op(ends = at_once, description = "A computer's node alone, for a run handed to it: its stream ends after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End } = 6,
    #[tool_op(ends = at_once, description = "Sent by itself: compute's own scheduled run alone. A run queued past the blocks its asker let it wait (unclaimed) expires, refusing its caller; one handed to a computer never does.", example = crate::examples::expire)]
    Expire { id: u64 } = 7,
    #[tool_op(ends = at_once, description = "A computer's node alone, for a run handed to it that its halo lost or that compute found after a reload with a failed source fetch: compute tells its caller a note whose requeued names the node and why, and hands the run out again under its id, from its start.", example = crate::examples::requeue)]
    Requeue { id: u64, why: String } = 9,
    #[tool_op(ends = at_once, description = "Sent by itself: once a node stopped running compute or took less of its work, compute goes through what it had been handed, a page a block. Any account, or a node an account claimed, may send it once a node holds compute's placement no more: up to limit of the runs handed to it are handed out again under their ids, each telling its caller a note whose requeued names the node and why, and of a computer off halo's list, its offer, how many runs it ran at once and how many places it kept go too. Answers Back with whether more of its runs are left, which a scheduled run books itself again for in the next block, or Placed, doing nothing, while the node still holds the placement.", returns = LostRuns, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 13,
    #[tool_op(ends = at_once, description = "A computer's node alone, for a run handed to it: how it ended and what it kept, each file with whether the run left it executable. compute commits the log and out to files under the folder the run's asker named, as itself, then tells the caller its end and ends its stream. Of many files it holds the last, once the others are in by KeptPart. A folder that refuses a part or changes between parts takes no more. The run ends saying why, with no snapshot, and keeps what went in.", example = crate::examples::kept_files)]
    KeptFiles {
        id: u64,
        events: u64,
        kept: KeptFiles,
    } = 14,
    #[tool_op(ends = at_once, description = "A computer's owner alone: how many runs it takes at a time, or null for the usual 8. How many of them it keeps for runs whose turn is first is KeepForFirst's to say. 0 empties it before it restarts: it is handed nothing more, and what it runs goes on to its end. Withdrawing its offer for that would leave the runs only it takes with nobody to wait for.", example = crate::examples::at_once)]
    AtOnce { node: Vec<u8>, runs: Option<u32> } = 17,
    #[tool_op(ends = at_once, description = "Sent by itself: a computer's placed code sends it whenever it reads its slot's terms, and compute then hands that computer the queued runs it takes until it holds as many as it runs at once. Any account, or a node an account claimed, may.", example = crate::examples::fill)]
    Fill { node: Vec<u8> } = 18,
    #[deprecated(
        note = "send nothing: halo tells compute by itself of a computer that runs it no more or takes less of its work"
    )]
    #[tool_op(ends = at_once, description = "Does nothing. Code of compute on a computer from before halo told it of its computers sent this as it loaded.")]
    Hear = 19,
    #[tool_op(ends = at_once, description = "A computer's node alone: a cancelled run it was handed is stopped or never started there, so the row that asks the node to stop it goes. assigned is the block the run was handed to it at.", example = crate::examples::stopped)]
    Stopped { id: u64, assigned: u64 } = 20,
    #[tool_op(ends = at_once, description = "Refused: a CI program asks for the run of a check by the runner trait, as any program asks for a run. It was how CI programs asked before that.")]
    #[deprecated(note = "asked for by the runner trait")]
    Check(Asked) = 21,
    #[tool_op(
        ends = at_once,
        description = "The next page of what compute's rows from earlier builds need. An upgrade starts it and compute books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed."
    )]
    CarryOn = 22,
    #[tool_op(ends = at_once, description = "A computer's node alone, where compute is placed and its core counts nothing else yet: how many bytes are free on the disk its runs are built on, once a run there has ended. Any later one says it with Uses. Disks answers what each said last.", example = crate::examples::disk_free)]
    DiskFree { free: u64 } = 23,
    #[tool_op(ends = at_once, description = "A computer's node alone, where compute is placed: what the network uses of that computer as its halo counts it, and what each run there uses, one that has just ended too. Its placed code sends it as a run starts where none ran, as each one ends, and every 60 blocks while any goes on, so a computer that runs nothing sends nothing. null is what a computer doesn't measure. after is the block of its last word, as it read that before it counted: a lower cpu_us than the last is of a halo that began again from nothing where after names that word, and else a count that lands late, which changes nothing measured since. Uses answers what each said last, EndedRuns what the runs that ended had used.", example = crate::examples::uses)]
    Uses { used: Open<InUse> } = 24,
    #[tool_op(ends = at_once, description = "A computer's owner alone: how many of the places it has for runs (AtOnce) it keeps for the runs that others wait behind, those whose turn is first, as the tests are that forge-ci runs before a merge. Any other run is handed to it only while more places than these are free, so one whose turn is first finds a place as it is asked for. They are among what AtOnce says: raise that too where the other runs are to have as many places as before. 0 keeps none, which is how a computer begins. Where all of its places are kept it takes no run of another turn. A run says its turn itself and nobody checks it: whoever may have runs there, as its halo slot's terms name them (callers), takes a kept place by saying first. KeptForFirst answers it.", example = crate::examples::keep_for_first)]
    KeepForFirst { node: Vec<u8>, places: u32 } = 25,
    #[tool_op(ends = at_once, description = "Whoever holds compute's name, or the validators' vote: what the commands of runs read of this network, where its members alone may read it. A command runs code of others, such as a build's libraries, and can send on whatever it reads. reads is nothing, these, programs by name, or everything. Without an account it is said of everyone's runs, and a run whose body says no reads of its own reads that much; with one, what that account's runs may read as well, once their body says so (the guide's ## What a run may say). null takes back what was said: everyone's runs then read the network's repositories alone, as on a network that begins, and an account's no more than everyone's. A run that waits is held to it as it starts. A computer whose core is from before this goes on letting a command read everything, and the run's notes say so. MayRead answers it.", example = crate::examples::allow_reads)]
    AllowReads {
        account: Option<AccountNumber>,
        reads: Option<Reads>,
    } = 26,
    #[tool_op(ends = at_once, description = "A computer's node alone, for a run handed to it that left many files: some of them, committed as KeptFiles commits them. So many in one block would hold up everybody's, so the node sends each part once the one before it is in, and the last with KeptFiles, which ends the run. assigned is the block the run was handed to it at. Where files refuses a part, no later one goes in and the run ends as KeptFiles says of a refusal.", example = crate::examples::kept_part)]
    KeptPart {
        id: u64,
        assigned: u64,
        files: Vec<KeptFile>,
    } = 27,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum State {
    Queued(Queued),
    Handed { call: Call, stopping: bool } = 2,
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
    #[tool_query(description = "What a run finds on one computer (toolchains, folders it may read, ports it may reach), or null where it is handed none: compute is not placed there, or its owner withdrew it.", example = crate::asks::offer)]
    Offer { node: Vec<u8> } = 0,
    #[ask(Reply::Offers(PageResponse<(Vec<u8>, crate::Offer)>))]
    #[tool_query(description = "The computers that take runs and what a run finds on each, by key, a page at a time: read it for the toolchains a run may name. Empty until somebody lends one, as the guide's ## Attach a computer shows.", example = crate::asks::offers)]
    Offers { page: PageRequest } = 1,
    #[ask(Reply::Run(Option<State>))]
    #[tool_query(description = "One run that is still open, queued or handed to a computer, with that computer, or null once it ended: its log is then in the folder it kept to. stopping is never true.", example = crate::asks::run)]
    Run { id: u64 } = 4,
    #[ask(Reply::Queued(PageResponse<crate::Queued>))]
    #[tool_query(description = "The runs waiting for a computer, whole, each with its command and inputs, oldest first, a page at a time. Glances answers the same in short.", example = crate::asks::queued)]
    Queued { page: PageRequest } = 5,
    #[ask(Reply::Terms(crate::Terms))]
    #[tool_query(description = "Whose runs one computer takes, as halo rules it for compute's slot there: the labels a run may want it by, whether it takes only a run that wants one of them (reserved), and the accounts that may ask it, null for anyone.", example = crate::asks::terms)]
    Terms { node: Vec<u8> } = 6,
    #[ask(Reply::Handed(PageResponse<Call>))]
    #[tool_query(description = "The runs one computer has and has not ended, whole, each with its command and inputs, a page at a time. Glances answers the same in short.", example = crate::asks::handed)]
    Handed { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::AtOnce(u32))]
    #[tool_query(description = "How many runs one computer takes at a time: what its owner said with AtOnce, else 8.", example = crate::asks::at_once)]
    AtOnce { node: Vec<u8> } = 10,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: run/<n> Comes until the run has ended and Came from then on. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::asks::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 11,
    #[ask(Reply::Glances(PageResponse<crate::Glance>))]
    #[tool_query(description = "What the computers run and what waits, in short, oldest first, a page at a time: with a node, those it has; without one, those that wait. Each says its number, its account, what its asker called it, the labels and toolchain it wants, whether someone waits on it (its turn is first or ahead), the folder it keeps to and since which block it waits or runs. Look at the line with this, and at one run whole with Run.", example = crate::asks::glances)]
    Glances {
        node: Option<Vec<u8>>,
        page: PageRequest,
    } = 12,
    #[ask(Reply::HowManyWait(u64))]
    #[tool_query(description = "How many runs wait for a computer, however many that is. Glances answers them.", example = crate::asks::how_many_wait)]
    HowManyWait = 13,
    #[ask(Reply::Disks(PageResponse<crate::Disk>))]
    #[tool_query(description = "How many bytes are free on the disk of each computer that takes runs, as it last said while a run went on there or as one ended, and in which block, by key, a page at a time. One whose core counts no disk isn't in it. How much a run could still write there, within what its owner lets the network use, is Uses's disk_room.", example = crate::asks::disks)]
    Disks { page: PageRequest } = 14,
    #[ask(Reply::Uses(PageResponse<Open<crate::ComputerUse>>))]
    #[tool_query(description = "What the network uses of each computer that takes runs, or of the one named by node, and each run that goes on there: CPUs on average over the last minute or two, in hundredths (1180 is 11.8); memory, with the files read into it apart, since those are given back once something needs the room; and what build caches keep on the disk. It is what the network uses and never the whole computer, as the computer last said it, in the block at: a run that goes on has it say so about once a minute, and one that ran nothing since says nothing new. null is what a computer doesn't measure, as a Mac doesn't measure most of it. How much its owner lets the network use is halo's (Lent). By key, a page at a time.", example = crate::asks::uses)]
    Uses {
        node: Option<Vec<u8>>,
        page: PageRequest,
    } = 15,
    #[ask(Reply::EndedRuns(Vec<Open<crate::EndedRun>>))]
    #[tool_query(description = "The last 20 runs that ended on one computer, the newest first: what each was, how it ended and whether memory ran out, how long it was there, the CPU time it took (over took_ms that is its CPUs on average), the most memory it was seen to hold, with how many other runs it shared the computer, and how much of the computer its owner let the network use then. Read it to see whether a build is short of something, and what a run had to share.", example = crate::asks::ended_runs)]
    EndedRuns { node: Vec<u8> } = 16,
    #[ask(Reply::KeptForFirst(u32))]
    #[tool_query(description = "How many of the places one computer has for runs, which AtOnce answers, it keeps for those whose turn is first: what its owner said with KeepForFirst, else 0. Read it where a run waits though the computer runs fewer than AtOnce says.", example = crate::asks::kept_for_first)]
    KeptForFirst { node: Vec<u8> } = 17,
    #[ask(Reply::LongestWaits(Vec<crate::LongestWait>))]
    #[tool_query(description = "For each turn (first, ahead, usual, last), the run id waiting longest for a computer now and since when, in Unix milliseconds. A run handed back starts a new wait. Where no timed run waits, id is null and since is the time of the reading (zero wait). Runs already waiting when compute began keeping times are not measured.", example = crate::asks::longest_waits)]
    LongestWaits = 18,
    #[ask(Reply::MayRead(crate::MayRead))]
    #[tool_query(description = "What the commands of runs read of this network: everyone's, and the accounts whose runs may read more once they say so, by number, a page at a time. Read it before a run's body says reads. What a command read stands at the end of its run's log, a line of the computer's.", example = crate::asks::may_read)]
    MayRead { page: PageRequest } = 19,
    #[ask(Reply::RunReads(Option<Reads>))]
    #[tool_query(description = "What the command of one open run reads of this network as things stand: what its body says, or everyone's where it says nothing. Refused where it says more than its account may have; null once the run ended. The computer that has the run asks it as the run starts.", example = crate::asks::run_reads)]
    RunReads { id: u64 } = 20,
}

/// What everyone's runs read, and what more those of some accounts may.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MayRead {
    pub everyone: Reads,
    pub accounts: PageResponse<(AccountNumber, Reads)>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LongestWait {
    pub turn: String,
    pub id: Option<u64>,
    pub since: u64,
}

/// The disk one computer's runs are built on: the bytes free there, and the block it said so in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Disk {
    pub node: Vec<u8>,
    pub free: u64,
    pub at: u64,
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
    Run(Option<State>) = 4,
    Queued(PageResponse<Queued>) = 5,
    Terms(Terms) = 6,
    Handed(PageResponse<Call>) = 8,
    AtOnce(u32) = 10,
    LinkEnds(::store::ends::Endings) = 11,
    Glances(PageResponse<Glance>) = 12,
    HowManyWait(u64) = 13,
    Disks(PageResponse<Disk>) = 14,
    Uses(PageResponse<Open<ComputerUse>>) = 15,
    EndedRuns(Vec<Open<EndedRun>>) = 16,
    KeptForFirst(u32) = 17,
    LongestWaits(Vec<LongestWait>) = 18,
    MayRead(MayRead) = 19,
    RunReads(Option<Reads>) = 20,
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
