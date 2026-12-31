//! What forge-ci keeps: the repositories it is turned on for, each run and each check as one row of
//! its own shape, and the indexes that find them.
use ::program::{Error, ExecCtx, Principal, QueryCtx, code, corrupt, not_found};
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use forge_ci_contract::runner::{CheckOutput, Input, Keep};
use forge_ci_contract::{Enrolment, Event, Need, State};
use store::{Item, Map, Renamed, Set};

pub(crate) const ENROLLED: Map<String, Enrolment> = Map::new("enrolled/");
pub(crate) const BOOKED: Map<(String, String), u64> = Map::new("booked/");
pub(crate) const LAST_RUN: Item<u64> = Item::new("last-run");
pub(crate) const LAST_CHECK: Item<u64> = Item::new("last-check");
pub(crate) const RUNS: Map<u64, RunRow> = Map::new("runs/");
pub(crate) const CHECKS: Map<u64, CheckRow> = Map::new("checks/");
pub(crate) const CHECKS_AT_COMMIT: Set<(String, String, u64)> = Set::new("at-commit/");
pub(crate) const CHECKS_OF_RUN: Set<(u64, u64)> = Set::new("of-run/");
pub(crate) const LAST_ASK: Item<u64> = Item::new("last-ask");
pub(crate) const ASKS: Map<u64, AskRow> = Map::new("asks/");
pub(crate) const RUNS_OF_ASK: Set<(u64, u64)> = Set::new("runs-of-ask/");
pub(crate) const ASKS_OF_RUN: Set<(u64, u64)> = Set::new("asks-of-run/");
pub(crate) const RUNS_OF_EVENT: Set<(String, Vec<u8>, u64)> = Set::new("by-event/");
pub(crate) const RUNS_ON_LINE: Set<(String, Vec<u8>, u64)> = Set::new("lines/");
pub(crate) const RUNS_WAITING: Set<u64> = Set::new("waits/");
pub(crate) const CHECKS_GOING: Set<(String, u64)> = Set::new("going/");
pub(crate) const CHECKS_OFFERED: Set<(u64, u64)> = Set::new("offered/");
pub(crate) const CHECK_HANDED_BY_MESSAGE: Map<u64, u64> = Map::new("handing/");
pub(crate) const CHECKS_UNTAKEN: Set<u64> = Set::new("untaken/");
pub(crate) const RUNS_HELD_ON_LANE: Set<(Vec<u8>, u64)> = Set::new("holding/");
pub(crate) const CHANGE_LANDED_AS: Map<(String, String), u64> = Map::new("landed/");
pub(crate) const LAST_RUN_PASSED: Map<(String, Vec<u8>, String), u64> = Map::new("passed/");
pub(crate) const LISTENERS: Map<(String, String), ListenerRow> = Map::new("listeners/");
pub(crate) const LISTENERS_AT: Set<(String, String, String)> = Set::new("listeners-at/");
pub(crate) const LISTENERS_AMISS: Set<(String, String)> = Set::new("listeners-amiss/");
pub(crate) const LISTENERS_BOOKED: Map<(String, String), u64> = Map::new("listeners-booked/");
pub(crate) const NAMES: Renamed = Renamed::new("ids/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    ENROLLED.table(),
    BOOKED.table(),
    LAST_RUN.table(),
    LAST_CHECK.table(),
    RUNS.table(),
    CHECKS.table(),
    CHECKS_AT_COMMIT.table(),
    CHECKS_OF_RUN.table(),
    LAST_ASK.table(),
    ASKS.table(),
    RUNS_OF_ASK.table(),
    ASKS_OF_RUN.table(),
    RUNS_OF_EVENT.table(),
    RUNS_ON_LINE.table(),
    RUNS_WAITING.table(),
    CHECKS_GOING.table(),
    CHECKS_OFFERED.table(),
    CHECK_HANDED_BY_MESSAGE.table(),
    CHECKS_UNTAKEN.table(),
    RUNS_HELD_ON_LANE.table(),
    CHANGE_LANDED_AS.table(),
    LAST_RUN_PASSED.table(),
    LISTENERS.table(),
    LISTENERS_AT.table(),
    LISTENERS_AMISS.table(),
    LISTENERS_BOOKED.table(),
    NAMES.table(),
];

/// One workflow file run for one event, read when it started, but for the commits of its inputs
/// where it waited: those as its turn came. Once started itself, one that `goes_on` keeps its line
/// beside a newer run. `awaited`: its file says someone waits on what a push of it makes. `approved`: the
/// change at whose head it runs was approved meanwhile, so its merge waits for what this says. `with`: what
/// its file has the runner told beside the rest, by job, of a run whose file a protected branch holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct RunRow {
    pub(crate) id: u64,
    pub(crate) repo: String,
    pub(crate) commit: String,
    pub(crate) workflow: String,
    pub(crate) name: Option<String>,
    pub(crate) event: Event,
    pub(crate) by: Option<Principal>,
    pub(crate) height: u64,
    pub(crate) error: Option<String>,
    pub(crate) notify: Option<Place>,
    pub(crate) target: Option<Beside>,
    pub(crate) goes_on: bool,
    pub(crate) cache: Option<Cached>,
    pub(crate) jobs: Vec<Job>,
    pub(crate) awaited: Later<bool>,
    pub(crate) approved: Later<bool>,
    pub(crate) with: Later<Vec<(String, String)>>,
}

/// A workflow file of a repository's default branch that listens, by the repository and its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct ListenerRow {
    pub(crate) name: Option<String>,
    pub(crate) hears: Vec<HeardAt>,
    pub(crate) spoke: Option<Spoke>,
    pub(crate) unanswered: Vec<Unanswered>,
}

/// An address as the file writes it, and as it is kept: under the id its program had when it was first
/// named, so a rename moves none. `silent` says why nothing comes there, until something does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct HeardAt {
    pub(crate) address: String,
    pub(crate) path: String,
    pub(crate) silent: Option<String>,
}

/// The newest run of a listening file that passed or failed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Spoke {
    pub(crate) run: u64,
    pub(crate) red: bool,
}

/// An announcement no run has answered by ending, by when it came, and the run made for it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Unanswered {
    pub(crate) since: u64,
    pub(crate) run: Option<u64>,
}

impl ListenerRow {
    pub(crate) fn is_red(&self) -> bool {
        let one_is_silent = self.hears.iter().any(|at| at.silent.is_some());
        one_is_silent || self.spoke.as_ref().is_some_and(|spoke| spoke.red)
    }
}

/// A call that asked for checks: what they are of, in words and as an address, and how many of the
/// events it brought are still to be acted on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct AskRow {
    pub(crate) of: String,
    pub(crate) link: Option<String>,
    pub(crate) to_act_on: u64,
}

/// A conversation, by its resource.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Place {
    pub(crate) program: String,
    pub(crate) kind: String,
    pub(crate) id: String,
}

/// The branch a run's commit is read against, at `commit`: the run's commit is `ahead` commits
/// past their common ancestor and the branch `behind`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Beside {
    pub(crate) branch: String,
    pub(crate) commit: String,
    pub(crate) ahead: u64,
    pub(crate) behind: u64,
}

/// The branch whose build state a run's jobs start from, and whether they write it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Cached {
    pub(crate) branch: String,
    pub(crate) writes: bool,
}

/// A job as its workflow file states it, its forge inputs at the commits its run last read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Job {
    pub(crate) id: String,
    pub(crate) runs_on: Vec<String>,
    pub(crate) toolchain: Option<String>,
    pub(crate) steps: Vec<String>,
    pub(crate) env: Vec<(String, String)>,
    pub(crate) inputs: Vec<Input>,
    pub(crate) needs: Vec<String>,
    pub(crate) runners: Vec<u64>,
    pub(crate) outputs: Keep,
}

/// One attempt of one job of a run.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct CheckRow {
    pub(crate) id: u64,
    pub(crate) run: u64,
    pub(crate) job: String,
    pub(crate) attempt: u32,
    pub(crate) state: State,
    pub(crate) handed: Option<Handed>,
    pub(crate) claimant: Option<u64>,
    pub(crate) at: Option<String>,
    pub(crate) queued: u64,
    pub(crate) started: Option<u64>,
    pub(crate) finished: Option<u64>,
    pub(crate) summary: String,
    pub(crate) log: Option<String>,
    pub(crate) met: Vec<Need>,
    pub(crate) outputs: Vec<CheckOutput>,
}

/// The program a check was handed to, by its account, and the bytes it is called with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Handed {
    pub(crate) account: u64,
    pub(crate) deliver: Vec<u8>,
}

impl RunRow {
    pub(crate) fn job(&self, id: &str) -> Result<&Job, Error> {
        self.jobs
            .iter()
            .find(|job| job.id == id)
            .ok_or_else(|| corrupt("runs/", &self.id.to_be_bytes(), "a check's job is missing"))
    }

    pub(crate) fn told_beside(&self, job: &str) -> &str {
        let Later(with) = &self.with;
        let of_the_job = with.iter().find(|(id, _)| id == job);
        of_the_job.map_or("", |(_, words)| words)
    }

    pub(crate) fn context(&self, check: &CheckRow) -> String {
        format!("{}#{}", self.workflow, check.job)
    }
}

pub(crate) fn next(ctx: &ExecCtx, counter: &Item<u64>) -> Result<u64, Error> {
    let n = counter
        .get(ctx)?
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "counter exhausted"))?;
    counter.put(ctx, &n);
    Ok(n)
}

pub(crate) fn load_check(ctx: &QueryCtx, id: u64) -> Result<CheckRow, Error> {
    CHECKS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "no check {id}: Checks lists the checks of a commit, each with its number"
        ))
    })
}

pub(crate) fn load_run(ctx: &QueryCtx, id: u64) -> Result<RunRow, Error> {
    RUNS.get(ctx, &id)?
        .ok_or_else(|| corrupt("runs/", &id.to_be_bytes(), "a check's run is missing"))
}

pub(crate) fn of_run(ctx: &QueryCtx, run: u64) -> Result<Vec<CheckRow>, Error> {
    CHECKS_OF_RUN
        .scan(ctx, CHECKS_OF_RUN.prefix_of(&run))?
        .into_iter()
        .map(|(_, id)| load_check(ctx, id))
        .collect()
}
