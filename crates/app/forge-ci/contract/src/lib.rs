//! The `forge-ci` program's contract: the ops it takes, the questions it answers, and what it asks
//! of whoever runs its checks (`runner`), for whoever speaks to it without its code.
mod examples;
pub mod runner;

use ::program::Principal;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use forge_contract::Watched;
use scheduler_contract::RunRefused;
pub use store::{PageRequest, PageResponse};

use runner::{CheckOffer, CheckOutput, Ended, Runner};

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

/// What a network publishes forge-ci with. With no runner, only checks whose jobs name accounts run.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Params {
    pub runner: Option<Runner>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "What runs a repository's checks: turn it on for a forge repository and each workflow file it keeps under .forge/workflows/, a TOML file as this program's guide shows it, starts on the events it names (a push, a change opened or updated, a dispatch, a trigger, a merge line's squash), each job one check. Use it to see what a commit's checks are doing and why one failed, to start or run one again, and, as a runner, to take checks and say how they ended. It runs nothing in a repository until someone who may change its settings turns it on there, so a mirror runs none of its source's jobs. It hears forge and reports each check to forge as a commit status of its own account, named <workflow file>#<job>; which statuses a repository requires before a merge stays forge's. A check runs on the program forge-ci's params name (compute, where a network says so), or on an account its job names as a runner."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Turn a repository's workflows on here: the TOML files under .forge/workflows/ at each commit, which \"A workflow file\" in this program's guide shows whole. A check waits queued while no machine that has its labels is offered. Where no computer offers to run any, whoever asked for the checks hears that at once and each stays queued until one does: tell them so, for a required check holds every merge until then. Whoever may change the repository's settings in forge. change, an open change of it, starts at its head as Start starts it; every other change starts with its next push, or with Start. Sent where they are on already it starts nothing, and whoever turned them on first stays named. Returns how many runs that started, and ends when their checks have.", returns = u64, example = crate::examples::enroll)]
    Enroll { repo: String, change: Option<u64> } = 0,
    #[tool_op(ends = later, description = "Run the workflows that take a trigger at a commit (a full id, or a branch for its newest commit), beside what already ran there; a workflow whose triggered run still goes there starts no second one. The runs start in the next block, and Checks at that commit lists them. Whoever may push to the repository; refused where the repository is not turned on, and at a commit a merge line is checking, whose own checks decide it. Ends when the checks it asks for have, or says that none run or that no computer is there to run them.", example = crate::examples::trigger)]
    Trigger { repo: String, commit: String } = 1,
    #[tool_op(ends = later, description = "Run one check again, as a new attempt of its job in the same run: one that ended, one that runs, or one no runner has claimed yet, whose own attempt is taken back. It keeps the commits of its inputs its run read; a run of which no runner ever claimed a check and none goes, such as one stopped while it waited, reads them anew. A check whose newer attempt still goes starts no other: name that attempt to take it back. The jobs of its run that need it, skipped or ended with a stopped run, wait for it again, unless a newer run replaced this one. Whoever may push to the repository; refused where a newer run took that one's place, while the check waits for a job or a run before it, and where an input to read anew cannot be read. Start starts a whole change. Ends when every check of that run has.", example = crate::examples::rerun)]
    Rerun { check: u64 } = 2,
    #[tool_op(ends = at_once, description = "A runner takes a queued check: an account its job names, or the program it was offered to. at is where it runs, as a duck:// path, like @ducktape-industries/compute/run/1, if it has one.", example = crate::examples::claim)]
    Claim { check: u64, at: Option<String> } = 3,
    #[tool_op(ends = at_once, description = "The runner that claimed a check says how it ended, with a line on why, its log (a files path or an address) and the files it produced, each a blob forge-ci then holds. A runner may end a check it was offered and never claimed only as Errored or Superseded.", example = crate::examples::report)]
    Report {
        check: u64,
        ended: Ended,
        summary: String,
        log: Option<String>,
        outputs: Vec<CheckOutput>,
    } = 4,
    #[tool_op(ends = later, description = "The program in the forge role tells the program in the ci role of one event in a repository, in the block it happened, as Happened tells of several. A refusal undoes nothing there: forge puts an errored status with the refusal on the commit it told of, and takes a change out of its merge line where forge-ci refuses the squash it was staged as.", example = crate::examples::heard)]
    Heard(Watched) = 5,
    #[tool_op(ends = at_once, description = "forge-ci's own scheduled run alone: act on an event forge told it a block before, whose end nobody hears, and where that is refused, write a run that says why.", example = crate::examples::act)]
    Act { event: Watched } = 6,
    #[tool_op(ends = at_once, description = "forge-ci alone: start and end what an event starts and ends. Returns the runs that answer it.", returns = Vec<u64>, example = crate::examples::make)]
    Make { event: Watched } = 7,
    #[tool_op(ends = at_once, description = "forge-ci alone: offer a ready check to its runner, by listing it for the accounts its job names or by calling the program forge-ci's params name, and end the check where nobody can be asked to run it or that program lets it go without a report.", example = crate::examples::hand)]
    Hand { check: u64 } = 8,
    #[tool_op(ends = at_once, description = "Turn a repository's workflows off here, which ends the checks still going there and runs none for what comes later. A status of theirs the repository requires (forge's StatusRequired) then comes from nobody, and no change merges until forge's RequireStatus with required false lifts it. Whoever may change the repository's settings in forge.", example = crate::examples::withdraw)]
    Withdraw { repo: String } = 9,
    #[tool_op(ends = later, description = "Start an open change's checks at its head, as opening it does: for one whose checks never ran, because forge-ci refused the news of it, was off then or came later. What runs or passed there already stands. Whoever may push to the repository; refused where the repository is not turned on, and where the change is merged or closed or its branch is gone. Returns how many runs it started, and ends when their checks have, or says that none run; one that no computer is there to take stays queued, and that is said at once.", returns = u64, example = crate::examples::start)]
    Start { repo: String, change: u64 } = 10,
    #[tool_op(ends = later, description = "The program in the forge role tells the program in the ci role what one op of its own made happen, every event at once, in the block it happened. forge-ci acts on each a block later. It ends when every check they start has ended, or says that none run where a change was opened or a dispatch sent; a push that starts no workflow file ends with this answer, and so does a squash staged in a merge line, whose end is the line's. A refusal undoes nothing there: forge puts an errored status with the refusal on each commit it told of, and takes a change out of its merge line where forge-ci refuses the squash it was staged as.", example = crate::examples::happened)]
    Happened { events: Vec<Watched> } = 11,
    #[tool_op(ends = at_once, description = "forge-ci's own scheduled run alone: act on an event that somebody asked for the checks of, a block after it was told, and where that is refused, write a run that says why. ask is the number forge-ci gave whoever asked.", example = crate::examples::act_for)]
    ActFor { ask: u64, event: Watched } = 12,
    #[tool_op(ends = at_once, description = "The scheduler alone: forge-ci's run that was to act on an event was refused, so a run says why and ask ends without that event's checks.", example = crate::examples::not_acted)]
    NotActed {
        ask: u64,
        event: Watched,
        refused: RunRefused,
    } = 13,
    #[tool_op(ends = at_once, description = "The program a check was offered to says that nobody there can take it as things stand, and why. The check stays queued with that line as its summary and runs once somebody does, while whoever asked for it hears now that it waits and for what, instead of waiting for an end that may never come.", example = crate::examples::untaken)]
    Untaken { check: u64, why: String } = 14,
    #[tool_op(ends = at_once, description = "Stop a run: every check of it that waits or runs ends Superseded, its runner is told to stop, and a run of its file that waited for it goes. It is how to hold what a dispatch or a push began, such as a release, without its reading as broken; Rerun of its first check starts it again. A check says which run it is of. Whoever may push to the repository; refused for a run that has ended, and for a merge line's, which forge's MergeLeave ends.", example = crate::examples::stop)]
    Stop { run: u64 } = 15,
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
    #[tool_query(description = "Whether a repository's workflows run here: who turned them on and at which block, or null where they do not.", example = crate::examples::enrolled)]
    Enrolled { repo: String } = 0,
    #[ask(Reply::Repos(PageResponse<(String, Open<Enrolment>)>))]
    #[tool_query(description = "The repositories whose workflows run here, a page at a time.", example = crate::examples::repos)]
    Repos { page: PageRequest } = 1,
    #[ask(Reply::Run(Option<Open<crate::Run>>))]
    #[tool_query(description = "One workflow file run for one event: what started it, and why it queued no check where it did not, such as a file that does not read. Runs lists an event's runs.", example = crate::examples::run)]
    Run { id: u64 } = 2,
    #[ask(Reply::Runs(PageResponse<Open<crate::Run>>))]
    #[tool_query(description = "The runs one event of a repository started, oldest first, a page at a time: a push to a branch, a change opened or updated, a dispatch by its name, a merge line's squash of a change, or a trigger. Latest answers the same newest first.", example = crate::examples::runs)]
    Runs {
        repo: String,
        event: Event,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Check(Option<Open<crate::Check>>))]
    #[tool_query(description = "One check: its state, why it ended so, its log, where it runs, what it needed and what it produced that the network still holds. One that stays queued waits for a machine that has its job's labels and toolchain: compute's Offers says what each has.", example = crate::examples::check)]
    Check { id: u64 } = 4,
    #[ask(Reply::Checks(PageResponse<Open<crate::Check>>))]
    #[tool_query(description = "The checks forge-ci keeps of a commit, oldest first, a page at a time. None here is not yet no tests: whoever else runs some reports them to forge, whose Statuses has every one of a commit, these too. A run that queued none (its file does not read, say) is in Runs alone, which says why.", example = crate::examples::checks)]
    Checks {
        repo: String,
        commit: String,
        page: PageRequest,
    } = 5,
    #[ask(Reply::Offered(PageResponse<Open<CheckOffer>>))]
    #[tool_query(description = "The checks waiting for an account their jobs name as a runner, each whole, a page at a time: what such a runner reads to find its work, then Claim takes one.", example = crate::examples::offered)]
    Offered { account: u64, page: PageRequest } = 6,
    #[ask(Reply::Offer(Option<Open<CheckOffer>>))]
    #[tool_query(description = "What a check's runner is asked to run, while the check waits for one or runs.", example = crate::examples::offer)]
    Offer { check: u64 } = 7,
    #[ask(Reply::Unstarted(Option<crate::Unstarted>))]
    #[tool_query(description = "Why a change that holds workflow files has no checks: nobody has turned its repository on here (Off, which Enroll ends), or it is on and none of them ran at the change's head (Missed, which Start ends). Null where its checks ran, run or are about to, where it holds no workflow files, and, once its repository is on, where none of them starts on a change.", example = crate::examples::unstarted)]
    Unstarted { repo: String, change: u64 } = 8,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: check/<n> Comes while the check goes, and Came with how it ended once it has. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 9,
    #[ask(Reply::Latest(PageResponse<Open<crate::Run>>))]
    #[tool_query(description = "The runs one event of a repository started, newest first, a page at a time: with a limit of 1, the run a dispatch, a branch's last push or a change has now.", example = crate::examples::latest)]
    Latest {
        repo: String,
        event: Event,
        page: PageRequest,
    } = 10,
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
