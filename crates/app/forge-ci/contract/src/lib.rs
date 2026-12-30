//! The `forge-ci` program's contract: the ops it takes, the questions it answers, and what it offers
//! the accounts that run its checks (`runner`), for whoever speaks to it without its code.
mod examples;
pub mod runner;

use ::program::Principal;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use forge_contract::Watched;
use scheduler_contract::RunRefused;
pub use store::{PageRequest, PageResponse};

use runner::{CheckOffer, CheckOutput, Ended};

pub const PROGRAM: &str = "ducktape-industries/forge-ci";
pub const ROLE: &str = "ci";
/// The folder of a repository whose `.toml` files are its workflow files.
pub const WORKFLOWS: &str = ".forge/workflows";

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Runs a repository's tests and other checks by itself: on each change, on each push, and on the commit each merge would make. Use it when somebody wants their code tested without asking each time, asks why a check is red or still waits, wants one run again or stopped, or wants something built whenever code lands. What runs stands in the repository, as TOML files under .forge/workflows/ whose jobs are one check each, and nothing runs until Enroll turns the repository on. forge-ci has no computers: compute, on most networks, runs each check on one that somebody lends, and where nobody does, checks wait. Which checks a merge needs is forge's to say (RequireStatus), and one build or test of your own is compute's. Its guide: `## Give a repository its checks`, `## When a check is red`, `## When a check waits`."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Turn a repository's checks on: from now on its workflow files, the TOML files under .forge/workflows/ that \"A workflow file\" in this program's guide shows whole, run on the events they name. Whoever may change the repository's settings in forge. Refused while such a file at the default branch's newest commit does not read, naming it and why. change, an open change of it, starts at its head now, as Start starts it; every other change starts with its next push, or with Start. Sent where they are on already it starts nothing, and whoever turned them on first stays named. A check no computer there can take stays queued until one can, and whoever asked hears that at once: tell the person so, for a required check holds every merge until then. Returns how many runs it started, and ends when their checks have; Checks says how each stands.", returns = u64, example = crate::examples::enroll)]
    Enroll { repo: String, change: Option<u64> } = 0,
    #[tool_op(ends = later, description = "Run a repository's workflow files at one commit now, beside what already ran there: commit is a full id, or a branch for its newest commit. Every file at it runs but one that says trigger = false, and one whose triggered run still goes there starts no second one. Whoever may push to the repository; refused where its checks are not on, and at a commit a merge line is testing, whose own checks decide it. Checks at that commit lists them. Ends when they have, or says that none run or that no computer is there to run them.", example = crate::examples::trigger)]
    Trigger { repo: String, commit: String } = 1,
    #[tool_op(ends = later, description = "Run one check again, as a new attempt of its job in the same run: one that ended, one that runs, or one still queued, whose own attempt is taken back and leaves no log. Read the log first: on the same commit the code fails the same way again. A check whose newer attempt still goes starts no other: name that attempt to take it back. It builds from the commits of its inputs its run read; a run of which no runner ever claimed a check and none goes, such as one stopped while it waited, reads them anew. The jobs of its run that need it, skipped or stopped with it, wait for it again, unless a newer run replaced this one. Whoever may push to the repository; refused where a newer run took that one's place, while the check waits for a job or a run before it, and where an input to read anew cannot be read. Start starts a whole change. Ends when every check of that run has. The new attempt is a check with a number of its own: Checks at its commit lists every attempt and how it stands.", example = crate::examples::rerun)]
    Rerun { check: u64 } = 2,
    #[tool_op(ends = at_once, description = "For a runner: take a queued check, as an account its job names or the program it was offered to. at is where it runs, as a duck:// path without the network, like @ducktape-industries/compute/run/1, if it has one. Refused for a check that is not queued.", example = crate::examples::claim)]
    Claim { check: u64, at: Option<String> } = 3,
    #[tool_op(ends = at_once, description = "For a runner: say how the check you claimed ended, with a line on why, its log (a files path or an address) and the files it produced, each a blob forge-ci then holds; a pass whose files it cannot hold ends errored. passed and failed speak of the code, errored of whatever was to run it. A check you were offered and never claimed ends only errored or superseded. Refused for one another runner claimed, and for one that ended.", example = crate::examples::report)]
    Report {
        check: u64,
        ended: Ended,
        summary: String,
        log: Option<String>,
        outputs: Vec<CheckOutput>,
    } = 4,
    #[tool_op(ends = later, description = "The program in the forge role alone: tells of one event in a repository, as Happened tells of several.", example = crate::examples::heard)]
    Heard(Watched) = 5,
    #[tool_op(ends = at_once, description = "forge-ci's own scheduled run alone: act on an event forge told it a block before, whose end nobody hears.", example = crate::examples::act)]
    Act { event: Watched } = 6,
    #[tool_op(ends = at_once, description = "forge-ci alone: start and end what an event starts and ends. Returns the runs that answer it.", returns = Vec<u64>, example = crate::examples::make)]
    Make { event: Watched } = 7,
    #[tool_op(ends = at_once, description = "forge-ci alone: offer a ready check to whoever is to run it, and end it errored where nobody can be asked or its runner lets it go without a report.", example = crate::examples::hand)]
    Hand { check: u64 } = 8,
    #[tool_op(ends = at_once, description = "Turn a repository's checks off: those still going end superseded, and nothing that comes later starts any. Whoever may change the repository's settings in forge. A check of theirs the repository requires (forge's StatusRequired) then comes from nobody and no change merges, so lift that as well, with forge's RequireStatus and required false.", example = crate::examples::withdraw)]
    Withdraw { repo: String } = 9,
    #[tool_op(ends = later, description = "Start an open change's checks at its head, as opening it does: for one whose checks never ran, because they were off then, forge-ci refused the news of it or came later (Unstarted says so). What runs or passed there already stands; Rerun runs one of those again. Whoever may push to the repository; refused where its checks are not on, and where the change is merged or closed or its branch is gone. Returns how many runs it started, and ends when their checks have, or says that none run; one that no computer is there to take stays queued, and that is said at once. Checks says how each stands.", returns = u64, example = crate::examples::start)]
    Start { repo: String, change: u64 } = 10,
    #[tool_op(ends = later, description = "The program in the forge role alone: tells what one op of its own made happen, every event at once, in the block it happened; forge-ci acts on each a block later. It ends when every check they start has ended, or says that none run where a change was opened or a dispatch sent; a push that starts no workflow file ends with this answer, and so does a squash staged in a merge line, whose end is the line's. A refusal undoes nothing in forge.", example = crate::examples::happened)]
    Happened { events: Vec<Watched> } = 11,
    #[tool_op(ends = at_once, description = "forge-ci's own scheduled run alone: act on an event whose checks' end somebody waits for. ask is the number forge-ci gave whoever waits.", example = crate::examples::act_for)]
    ActFor { ask: u64, event: Watched } = 12,
    #[tool_op(ends = at_once, description = "The scheduler alone: forge-ci's run that was to act on an event was refused, so a run says why and ask ends without that event's checks.", example = crate::examples::not_acted)]
    NotActed {
        ask: u64,
        event: Watched,
        refused: RunRefused,
    } = 13,
    #[tool_op(ends = at_once, description = "For a runner: say that nobody on your side can take a check you were offered as things stand, and why. The check stays queued with that line as its summary and runs once somebody does, while whoever asked for it hears now that it waits and for what.", example = crate::examples::untaken)]
    Untaken { check: u64, why: String } = 14,
    #[tool_op(ends = at_once, description = "Stop a run: every check of it that waits or runs ends superseded, its runner is told to stop, and a run of its file that waited for it goes. It is how to hold what a dispatch or a push began, such as a release, without its reading as broken; Rerun of its first check starts it again. A check says which run it is of. Whoever may push to the repository; refused for a run that has ended, and for a merge line's, which forge's MergeLeave ends.", example = crate::examples::stop)]
    Stop { run: u64 } = 15,
    #[tool_op(ends = at_once, description = "What the program running a check says of its run as it goes and as it ends, one event of the runner trait's: the check is Running once a machine has it, and ends as the run did.", example = crate::examples::told)]
    Told { check: u64, event: runner::RunEvent } = 16,
    #[tool_op(ends = at_once, description = "forge-ci's own scheduled run alone: start, at the default branch's newest commit, the workflow files of a repository that listen at an address where something was announced a block before.", example = crate::examples::start_announced)]
    StartAnnounced { repo: String, address: String } = 17,
    #[tool_op(ends = at_once, description = "The scheduler alone: forge-ci's run that was to start the files that listen at an address was refused, so a run of each says why.", example = crate::examples::not_started)]
    NotStarted {
        repo: String,
        address: String,
        refused: RunRefused,
    } = 18,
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
    #[ask(Reply::Enrolled(Option<Open<Enrolment>>))]
    #[tool_query(description = "Whether a repository's checks are on: who turned them on and at which block, or null where they are off, which Enroll ends.", example = crate::examples::enrolled)]
    Enrolled { repo: String } = 0,
    #[ask(Reply::Repos(PageResponse<(String, Open<Enrolment>)>))]
    #[tool_query(description = "The repositories whose checks are on, a page at a time.", example = crate::examples::repos)]
    Repos { page: PageRequest } = 1,
    #[ask(Reply::Run(Option<Open<crate::Run>>))]
    #[tool_query(description = "One workflow file run for one event: what started it, its jobs, and in error why it started no check where it did not, such as a file that does not read. Runs lists an event's runs.", example = crate::examples::run)]
    Run { id: u64 } = 2,
    #[ask(Reply::Runs(PageResponse<Open<crate::Run>>))]
    #[tool_query(description = "The runs one event of a repository started, oldest first, a page at a time. event is a push to a branch (its full ref), a change opened or updated (each its own), a dispatch by its name, a merge line's squash of a change, or \"trigger\". Latest answers the same newest first.", example = crate::examples::runs)]
    Runs {
        repo: String,
        event: Event,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Check(Option<Open<crate::Check>>))]
    #[tool_query(description = "One check by its number: its state, in summary why, its log (a path of files), its commit and run, where it runs, what it needed and what it produced that the network still holds. failed speaks of the code, errored of its file or of whatever was to run it; superseded says that something newer came or somebody stopped it, skipped that a job it needs did not pass; queued waits for a computer, waiting for a job or a run before it.", example = crate::examples::check)]
    Check { id: u64 } = 4,
    #[ask(Reply::Checks(PageResponse<Open<crate::Check>>))]
    #[tool_query(description = "The checks of a commit, oldest first, a page at a time, each as Check answers it, a job run again once for each attempt. None here is not yet no tests: whoever else runs some reports them to forge, whose Statuses has every one of a commit, these too. A run that started none (its file does not read, say) is in Runs alone, which says why.", example = crate::examples::checks)]
    Checks {
        repo: String,
        commit: String,
        page: PageRequest,
    } = 5,
    #[ask(Reply::Offered(PageResponse<Open<CheckOffer>>))]
    #[tool_query(description = "For a runner: the checks waiting for an account their jobs name, each whole, a page at a time. Claim takes one.", example = crate::examples::offered)]
    Offered { account: u64, page: PageRequest } = 6,
    #[ask(Reply::Offer(Option<Open<CheckOffer>>))]
    #[tool_query(description = "What a check's runner is asked to run, while the check waits for one or runs; null otherwise.", example = crate::examples::offer)]
    Offer { check: u64 } = 7,
    #[ask(Reply::Unstarted(Option<crate::Unstarted>))]
    #[tool_query(description = "Why a change that holds workflow files has no checks: nobody has turned its repository on here (off, which Enroll ends), or it is on and none of them ran at the change's head (missed, which Start ends). Null where its checks ran, run or are about to, where it holds no workflow files, and, once its repository is on, where none of them starts on a change.", example = crate::examples::unstarted)]
    Unstarted { repo: String, change: u64 } = 8,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: check/<n> Comes while the check goes, and Came with how it ended once it has. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 9,
    #[ask(Reply::Latest(PageResponse<Open<crate::Run>>))]
    #[tool_query(description = "The runs one event of a repository started, newest first, a page at a time: with a limit of 1, the run a dispatch, a branch's last push or a change has now. The events are Runs'.", example = crate::examples::latest)]
    Latest {
        repo: String,
        event: Event,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Listeners(PageResponse<Open<Listener>>))]
    #[tool_query(description = "The workflow files that start on announcements (announced under [on]), of every repository whose checks are on, a page at a time: the addresses each hears, with why nothing comes at one, its newest run on the default branch that passed or failed, whether the file is red now, and since when (ms) something announced to it has had no run that ended, or null where none waits. With amiss true, only those that are red or whose announcement waits.", example = crate::examples::listeners)]
    Listeners { amiss: bool, page: PageRequest } = 11,
    #[ask(Reply::WaitForHead(Vec<String>))]
    #[tool_query(description = "The checks of a commit a merge line tests that wait for what their file says at the change's own head, each by its context (its file and job, like lint.toml#clippy): their file says stands, so nothing runs for them at this commit unless the head's are stopped. Empty where none waits so. Whoever tests changes in a line starts on the next meanwhile, as forge does.", example = crate::examples::wait_for_head)]
    WaitForHead { repo: String, commit: String } = 12,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Enrolled(Option<Open<Enrolment>>) = 0,
    Repos(PageResponse<(String, Open<Enrolment>)>) = 1,
    Run(Option<Open<Run>>) = 2,
    Runs(PageResponse<Open<Run>>) = 3,
    Check(Option<Open<Check>>) = 4,
    Checks(PageResponse<Open<Check>>) = 5,
    Offered(PageResponse<Open<CheckOffer>>) = 6,
    Offer(Option<Open<CheckOffer>>) = 7,
    Unstarted(Option<Unstarted>) = 8,
    LinkEnds(::store::ends::Endings) = 9,
    Latest(PageResponse<Open<Run>>) = 10,
    Listeners(PageResponse<Open<Listener>>) = 11,
    WaitForHead(Vec<String>) = 12,
}

/// Who turned a repository's workflows on, and when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Enrolment {
    pub by: u64,
    pub height: u64,
}

abi::words! {
    /// Why a change that holds workflow files has no checks.
    pub enum Unstarted {
        /// Its repository is not turned on.
        Off = 0,
        /// It is, and no workflow file ran at the change's head.
        Missed = 1,
    }
}

/// Where a check stands; errored says its runner broke, not the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    /// Offered to its runner.
    Queued,
    /// Its runner claimed it.
    Running,
    Passed,
    Failed,
    Errored,
    /// A newer push, dispatch, attempt or change head ended it, or somebody stopped its run.
    Superseded,
    /// A job it needs has not passed yet, its run waits for the one of its file before it to end, or,
    /// at a change's squash, for what its file says at the change's head.
    Waiting,
    /// A job it needs ended other than passed, an input of its run could not be read as the run's
    /// turn came, or, at a change's squash, another job of its file failed at the change's head.
    Skipped,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Queued => "queued",
            State::Running => "running",
            State::Passed => "passed",
            State::Failed => "failed",
            State::Errored => "errored",
            State::Superseded => "superseded",
            State::Waiting => "waiting",
            State::Skipped => "skipped",
        }
    }

    pub fn going(self) -> bool {
        matches!(self, State::Queued | State::Running | State::Waiting)
    }
}

/// What started a run; `Opened` and `Updated` may run steps the run's commit never held (README).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Event {
    Push {
        reference: Vec<u8>,
    },
    Opened {
        n: u64,
    },
    Updated {
        n: u64,
    },
    Trigger,
    Dispatch {
        event_type: String,
    },
    /// The squash change `n`'s merge line staged: only the jobs its repository requires.
    Merge {
        n: u64,
    },
    /// Something was announced at or below an address the file names. Nothing of it reaches the job.
    Announced {
        address: String,
    },
}

/// A workflow file of a default branch that starts on announcements. `file` is the repository and the
/// file in one, as its figures name it; `run` the newest that passed or failed; `red` whether that one
/// failed or nothing comes at one of the addresses; `unanswered` when (ms) the first announcement came
/// that no run has answered by ending.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listener {
    pub file: String,
    pub repo: String,
    pub workflow: String,
    pub name: Option<String>,
    pub addresses: Vec<ListensAt>,
    pub run: Option<u64>,
    pub red: bool,
    pub unanswered: Option<u64>,
}

/// An address a workflow file hears; `silent` says why nothing comes there, as its program answered
/// when the file was last read, or when what was announced there last closed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ListensAt {
    pub address: String,
    pub silent: Option<String>,
}

/// One workflow file run for one event; `error` says why it queued no check.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub id: u64,
    pub repo: String,
    pub commit: String,
    pub workflow: String,
    pub name: Option<String>,
    pub event: Event,
    pub by: Option<Principal>,
    pub height: u64,
    pub error: Option<String>,
    pub target: Option<Target>,
    pub jobs: Vec<String>,
}

/// The branch a run's commit is checked against, at the commit it held when the run started.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Target {
    pub branch: String,
    pub commit: String,
}

/// One attempt of one job of a run; `summary` says why it ended so, and `outputs` lists what it
/// produced that the network still holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Check {
    pub id: u64,
    pub run: u64,
    pub repo: String,
    pub commit: String,
    pub workflow: String,
    pub job: String,
    pub attempt: u32,
    pub state: State,
    pub runners: Vec<u64>,
    pub claimant: Option<u64>,
    pub queued: u64,
    pub started: Option<u64>,
    pub finished: Option<u64>,
    pub summary: String,
    pub log: Option<String>,
    pub at: Option<String>,
    pub needs: Vec<Need>,
    pub outputs: Vec<CheckOutput>,
}

/// A job a check needs, and the passed check of it that met the need.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Need {
    pub job: String,
    pub check: Option<u64>,
}
