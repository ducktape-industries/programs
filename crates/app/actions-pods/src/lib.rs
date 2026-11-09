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

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::rules::{CONCURRENT, PODS, PROGRESS, RUNS, WAITING};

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
    #[tool_op(description = "This program's own scheduled run alone: claim an offered check and ask compute for its run, which machines whose offer covers the check's want take. A check past the concurrent limit waits; waiting checks take room oldest first.", example = crate::examples::run)]
    Run { check: u64 } = 1,
    #[tool_op(description = "From compute only: an event of a check's run. Its alive beats keep how far the check got, and stop a run whose check no longer runs or ran past its job's time limit; its ended or refused event finishes the check.", example = crate::examples::heard)]
    Heard { check: u64, event: Event } = 2,
    #[tool_op(description = "Settle every run this runner holds against its check: a run whose check no longer runs is stopped and let go, one a later attempt superseded is retired, and waiting checks are tried again. Open to anyone.", example = crate::examples::sweep)]
    Sweep = 3,
    #[tool_op(description = "How many runs this runner holds at once (unset: 1), at least 1; a check offered past it waits until one of its runs ends. The validators' vote, or an account holding this program's name in the programs role (programs Owner).", example = crate::examples::set_concurrent)]
    SetConcurrent { most: u64 } = 5,
    #[tool_op(description = "Register this runner with actions again, under the labels its params in the programs role name now (each of `labels`, and each label `wants` maps), as `init` did, since a Set runs no `init`. Open to anyone: it reads the labels from the programs role, never from its sender.", example = crate::examples::register)]
    Register = 6,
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
// a check no label of `wants` matches asks the default want.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub labels: Vec<String>,
    pub wants: Vec<(String, compute::Want)>,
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
    #[tool_query(description = "A check this runner ran: its compute run, the block time between its offer and its run, and the seconds between its run's alive beats; or null.", example = crate::examples::run_of)]
    Run { check: u64 },
    #[ask(Reply::Pods(Vec<(u64, PodRow)>))]
    #[reads(PODS)]
    #[tool_query(description = "Every run this runner holds, by check, each with its compute run once an event named it.", example = crate::examples::pods)]
    Pods,
    #[ask(Reply::Waiting(Vec<u64>))]
    #[reads(WAITING)]
    #[tool_query(description = "The checks still queued that wait for room in the concurrent limit.", example = crate::examples::waiting)]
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
        Op::Heard { check, event } => (
            format!("Hear check {check}'s run {} event {}", event.id, event.seq),
            vec![
                field("check", Value::count(*check)),
                field("data", Value::count(event.data.len() as u64)),
            ],
        ),
        Op::Sweep => ("Settle the runs of checks".to_owned(), Vec::new()),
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
        Op::SetConcurrent { most: 1 },
        Op::Register,
    ];
    assert_eq!(abi::encode(&offer)[..1], offered_as());
    assert_eq!(abi::encode(&heard)[..9], heard_as(9));
    let firsts: Vec<u8> = tags.iter().map(|op| abi::encode(op)[0]).collect();
    assert_eq!(firsts, [1, 3, 5, 6]);
}
