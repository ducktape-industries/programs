//! The `actions-pods` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;
mod rules;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use compute::Event;
pub use rules::{ON_A_MACHINE, PODS, PROGRESS, RUNS};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/actions-pods";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How forge's checks run with no CI machine of their own: each check goes to compute. Agents seldom call it, except to see why a check did not start. An actions runner that runs each check it is offered as a compute run: it claims the check, hears the run's events, records its outputs as the check's, reports how it ended and lets the run go."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "From actions only: a check offered to this runner, whose run it books for the block after (actions' Register deliver is this tag).", example = crate::examples::offer)]
    Offer(actions_contract::Offer) = 0,
    #[tool_op(description = "This program's own scheduled run alone: claim an offered check and ask compute for its run, which machines whose offer covers the check's want take. No count holds a check back: a run waits in compute's queue until compute hands it to a machine that takes it.", example = crate::examples::run)]
    Run { check: u64 } = 1,
    #[tool_op(description = "From compute only: an event of a check's run. Its alive beats keep how far the check got, and stop a run whose check no longer runs; its ended or refused event finishes the check.", example = crate::examples::heard)]
    Heard { check: u64, event: Event } = 2,
    #[tool_op(description = "Settle every run this runner holds against its check: a run whose check no longer runs is stopped and let go, and one a later attempt superseded is retired. Open to anyone.", example = crate::examples::sweep)]
    Sweep = 3,
    #[tool_op(description = "Register this runner with actions again, under the labels its params in the programs role name now (each of `labels`, and each label `wants` maps), as `init` did, since a Set runs no `init`. Open to anyone: it reads the labels from the programs role, never from its sender.", example = crate::examples::register)]
    Register = 6,
    #[tool_op(description = "Anyone: delete up to limit of the started/ rows this runner kept for checks in flight while checks had a time limit, and answer how many it deleted (0 once none is left).", returns = u32, example = crate::examples::migrate)]
    Migrate { limit: u32 } = 7,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunRow {
    pub check: u64,
    pub run: Option<u64>,
    pub block_ms: u64,
    pub every: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PodRow {
    pub run: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Machine {
    QueuedForAMachine,
    Claimed(u64),
    LetGo(Option<u64>),
}

impl Machine {
    pub fn of(run: Option<u64>, held: bool, on_a_machine: Option<u64>) -> Self {
        match (held, on_a_machine) {
            (false, _) => Machine::LetGo(run),
            (true, Some(run)) => Machine::Claimed(run),
            (true, None) => Machine::QueuedForAMachine,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunView {
    pub check: u64,
    pub machine: Machine,
    pub block_ms: u64,
    pub every: u64,
}

impl RunView {
    pub fn of(row: RunRow, held: bool, on_a_machine: Option<u64>) -> Self {
        RunView {
            check: row.check,
            machine: Machine::of(row.run, held, on_a_machine),
            block_ms: row.block_ms,
            every: row.every,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PodView {
    pub machine: Machine,
}

impl PodView {
    pub fn of(row: PodRow, on_a_machine: Option<u64>) -> Self {
        PodView {
            machine: Machine::of(row.run, true, on_a_machine),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Progress {
    pub height: u64,
    pub time: u64,
    pub log: LogRead,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum LogRead {
    Read { bytes: u64, line: String },
    Unread(String),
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
    #[ask(Reply::Run(Option<RunView>))]
    #[reads(RUNS, PODS, ON_A_MACHINE)]
    #[tool_query(description = "A check this runner ran: queued for a machine (again once compute requeues or evicts its run), the compute run a machine has, or let go, with the compute run it had if any; the block time between its offer and its run, and the seconds between its run's alive beats; or null.", example = crate::examples::run_of)]
    Run { check: u64 } = 0,
    #[ask(Reply::Pods(PageResponse<(u64, PodView)>))]
    #[reads(PODS, ON_A_MACHINE)]
    #[tool_query(description = "A page of the runs this runner holds, by check, each queued for a machine (again once compute requeues or evicts it) or with the compute run a machine has.", example = crate::examples::pods)]
    Pods { page: PageRequest } = 1,
    #[ask(Reply::Progress(Option<Progress>))]
    #[reads(PROGRESS)]
    #[tool_query(description = "How far a running check got, as its run's latest alive beat said: the block height and time the beat was heard, and its log's size in bytes and last line, or why the machine could not read them; null before the first beat that reads the log, and once the check ends.", example = crate::examples::progress)]
    Progress { check: u64 } = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Run(Option<RunView>) = 0,
    Pods(PageResponse<(u64, PodView)>) = 1,
    Progress(Option<Progress>) = 4,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
