//! The `actions-pods` program: an `actions` runner that runs each check it claims as a run of a
//! compute machine, through egress, hears the run end as a stream, records its outputs, reports the
//! check and lets the run go; `Sweep` settles the runs a check left (`rules.rs`).
mod examples;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use abi::role::egress::Event;
pub use program::ActionsPods;

use ::program::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::rules::{CONCURRENT, PODS, PROGRESS, RUNS, WAITING};

pub const PROGRAM: &str = "actions-pods";
// The egress service the runs go through: routed through resources kind `compute` to a machine
// offering `runner=landlock`.
pub const SERVICE: &str = "compute-builds";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "An actions runner that runs each check it is offered as a run of a compute machine, through egress: it claims the check, hears the run end as a stream, records its outputs as the check's, reports how it ended and lets the run go."
)]
pub enum Op {
    #[tool_op(description = "From actions only: a check offered to this runner, whose run it books for the block after (actions' Register deliver is this tag).", example = crate::examples::offer)]
    Offer(actions::Offer),
    #[tool_op(description = "This program's own scheduled run alone: start an offered check as a run of a compute machine, claim it, wait for the run to end, record its outputs, report it and let the run go. A check past the concurrent limit, or whose run no machine started, waits; waiting checks take room oldest first.", example = crate::examples::run)]
    Run { check: u64 },
    #[tool_op(description = "From the egress role only: an event of a run's streamed wait; the ended event is kept for the frame that waits on that run, any other event of a check past its job's time limit finishes that check, and an event that reaches code other than the one that waited on its run (a Set of this program cut that frame off) books the check's Resume the block after.", example = crate::examples::heard)]
    Heard(Event),
    #[tool_op(description = "Settle every run this runner holds against its check: a run whose check no longer runs is stopped, one an update of this program cut off is taken up again, and waiting checks are tried again. Open to anyone.", example = crate::examples::sweep)]
    Sweep,
    #[tool_op(description = "This program's own scheduled run alone, the block after a Sweep, or an event of the run's own wait, found a run an update cut off: wait for that run again and finish its check.", example = crate::examples::resume)]
    Resume { check: u64 },
    #[tool_op(description = "How many runs this runner holds at once (unset: 1), at least 1; a check offered past it waits until one of its runs ends. The validators' vote, or an account holding this program's name in the programs role (programs Owner).", example = crate::examples::set_concurrent)]
    SetConcurrent { most: u64 },
    #[tool_op(description = "Register this runner with actions again, under the labels its params in the programs role name now (each of `labels`, and each label `services` maps), as `init` did, since a Set runs no `init`. Open to anyone: it reads the labels from the programs role, never from its sender.", example = crate::examples::register)]
    Register,
}

// The tag actions offers checks under, and the one egress streams a wait's events under.
pub fn offered_as() -> Vec<u8> {
    vec![0]
}

pub fn heard_as() -> Vec<u8> {
    vec![2]
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub labels: Vec<String>,
    pub services: Vec<(String, String)>,
}

impl Config {
    pub fn registered(&self) -> Vec<String> {
        let mut labels = self.labels.clone();
        for (label, _) in &self.services {
            if !labels.contains(label) {
                labels.push(label.clone());
            }
        }
        labels
    }

    pub fn service_for(&self, runs_on: &[String]) -> String {
        self.services
            .iter()
            .find(|(label, _)| runs_on.contains(label))
            .map_or_else(|| SERVICE.to_owned(), |(_, service)| service.clone())
    }
}

// A check this runner ran: its run (`pod`), the block time measured between its offer and its run,
// the trip its run's start took to land, and the seconds between the wait's alive events.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunRow {
    pub check: u64,
    pub pod: Option<String>,
    pub block_ms: u64,
    pub trip_ms: u64,
    pub every: u64,
}

// A run this runner holds (`pod`), from the moment its machine names it until a frame lets it go,
// and the code this program ran when it started or took it up (None where the programs role
// answers nothing): a frame parked on the run ends when that code changes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PodRow {
    pub pod: String,
    pub code: Option<BlobId>,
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
pub enum Query {
    #[ask(Reply::Run(Option<RunRow>))]
    #[reads(RUNS)]
    #[tool_query(description = "A check this runner ran: its run's name, the block time between its offer and its run, the milliseconds its run's start took to land, and the seconds between its wait's alive events; or null.", example = crate::examples::run_of)]
    Run { check: u64 },
    #[ask(Reply::Pods(Vec<(u64, PodRow)>))]
    #[reads(PODS)]
    #[tool_query(description = "Every run this runner holds, by check, each with the code this program ran when it started or took it up.", example = crate::examples::pods)]
    Pods,
    #[ask(Reply::Waiting(Vec<u64>))]
    #[reads(WAITING)]
    #[tool_query(description = "The checks still queued that wait for room in the concurrent limit, or for a run no machine started.", example = crate::examples::waiting)]
    Waiting,
    #[ask(Reply::Concurrent(u64))]
    #[reads(CONCURRENT)]
    #[tool_query(description = "How many runs this runner holds at once: 1 until SetConcurrent says otherwise.", example = crate::examples::concurrent)]
    Concurrent,
    #[ask(Reply::Progress(Option<Progress>))]
    #[reads(PROGRESS)]
    #[tool_query(description = "How far a running check got, as its run's latest alive beat said: the block height and time the beat was heard, and its log's size in bytes and last line, or why the machine could not read them; null before the first beat that reads the log, and once the check ends.", example = crate::examples::progress)]
    Progress { check: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Run(Option<RunRow>),
    Pods(Vec<(u64, PodRow)>),
    Waiting(Vec<u64>),
    Concurrent(u64),
    Progress(Option<Progress>),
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
        Op::Heard(event) => (
            format!("Hear request {}'s event {}", event.id, event.seq),
            vec![field("data", Value::count(event.data.len() as u64))],
        ),
        Op::Sweep => ("Settle the runs of checks".to_owned(), Vec::new()),
        Op::Resume { check } => (
            format!("Take up check {check}'s run again"),
            vec![field("check", Value::count(*check))],
        ),
        Op::SetConcurrent { most } => (
            format!("Hold at most {most} runs at once"),
            vec![field("most", Value::count(*most))],
        ),
        Op::Register => ("Register with actions again".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Offer",
            "Run",
            "Heard",
            "Sweep",
            "Resume",
            "SetConcurrent",
            "Register"
        ]
    );
}

#[test]
fn the_tags_are_the_ops_own() {
    let offer = Op::Offer(actions::Offer { check: 1 });
    let heard = Op::Heard(Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    });
    assert_eq!(abi::encode(&offer)[..1], offered_as());
    assert_eq!(abi::encode(&heard)[..1], heard_as());
}
