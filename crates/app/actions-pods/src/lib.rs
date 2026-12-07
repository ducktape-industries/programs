//! The `actions-pods` program: an `actions` runner that runs each check it claims as one compute
//! run, hears that run's events, records its outputs, reports the check and lets the run go;
//! `Sweep` settles the runs a check left (`rules.rs`).
mod examples;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use compute::Event;
pub use program::ActionsPods;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::rules::{ON_A_MACHINE, PODS, PROGRESS, RUNS};

pub const PROGRAM: &str = "actions-pods";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "An actions runner that runs each check it is offered as a compute run: it claims the check, hears the run's events, records its outputs as the check's, reports how it ended and lets the run go."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "From actions only: a check offered to this runner, whose run it books for the block after (actions' Register deliver is this tag).", example = crate::examples::offer)]
    Offer(actions::Offer) = 0,
    #[tool_op(description = "This program's own scheduled run alone: claim an offered check and ask compute for its run, which machines whose offer covers the check's want take. No count holds a check back: compute hands each run to the next machine in turn that takes it.", example = crate::examples::run)]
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

// The tag actions offers checks under, and the one compute delivers a check's run events under.
pub fn offered_as() -> Vec<u8> {
    vec![0]
}

pub fn heard_as(check: u64) -> Vec<u8> {
    let mut tag = vec![2];
    tag.extend(abi::encode(&check));
    tag
}

// The labels it registers under, and the compute want a check whose runs-on holds a label asks;
// a check no label of `wants` matches asks the default want. A check's run writes the cache line of
// the first ref of `lines` whose history holds its commit, and otherwise only reads the first's.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub labels: Vec<String>,
    pub wants: Vec<(String, compute::Want)>,
    pub lines: Vec<String>,
}

impl Config {
    pub fn registered(&self) -> Vec<String> {
        let mut labels = self.labels.clone();
        for (label, _) in &self.wants {
            if !labels.contains(label) {
                labels.push(label.clone());
            }
        }
        labels
    }

    pub fn want_for(&self, runs_on: &[String]) -> compute::Want {
        self.wants
            .iter()
            .find(|(label, _)| runs_on.contains(label))
            .map(|(_, want)| want.clone())
            .unwrap_or_default()
    }
}

// A check this runner ran: its compute run once an event named it, the block time measured
// between its offer and its run, and the seconds between its run's alive beats.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunRow {
    pub check: u64,
    pub run: Option<u64>,
    pub block_ms: u64,
    pub every: u64,
}

// A run this runner holds, from its claim until a frame lets it go: its compute run once an
// event named it.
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
#[ask(ActionsPods)]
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

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Offer(offer) => (
            format!("Take check {}", offer.check),
            vec![field("check", Value::count(offer.check))],
        ),
        Op::Run { check } => (
            format!("Run check {check} on a compute machine"),
            vec![field("check", Value::count(*check))],
        ),
        Op::Heard { check, event } => (
            format!("Hear check {check}'s run {} event {}", event.id, event.seq),
            vec![
                field("check", Value::count(*check)),
                field("data", Value::count(event.data.len() as u64)),
            ],
        ),
        Op::Sweep => ("Settle the runs of checks".to_owned(), Vec::new()),
        Op::Register => ("Register with actions again".to_owned(), Vec::new()),
        Op::Migrate { limit } => (
            format!("Delete up to {limit} time-limit rows"),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn the_tags_are_the_ops_own() {
    let offer = Op::Offer(actions::Offer { check: 1 });
    let event = Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    };
    let heard = Op::Heard { check: 9, event };
    let tags = [
        Op::Run { check: 1 },
        Op::Sweep,
        Op::Register,
        Op::Migrate { limit: 1 },
    ];
    assert_eq!(abi::encode(&offer)[..1], offered_as());
    assert_eq!(abi::encode(&heard)[..9], heard_as(9));
    let firsts: Vec<u8> = tags.iter().map(|op| abi::encode(op)[0]).collect();
    assert_eq!(firsts, [1, 3, 6, 7]);
    assert!(
        Op::try_from_slice(&[5]).is_err(),
        "SetConcurrent's tag stays retired"
    );
}
