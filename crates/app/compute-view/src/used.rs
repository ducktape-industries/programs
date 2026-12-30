//! What the network uses of a computer, what each run uses of it and what the ended ones used, as compute
//! tells it, beside how much of the computer its owner lets the network use, which halo holds.
use abi::role::halo::Share;
use compute_contract::{ComputerUse, EndedRun, Outcome};
use serde::{Deserialize, Serialize};

use crate::{Placed, Run, What};

/// The most of a computer its owner lets the network use, none of a kind without a limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// In hundredths.
    pub cpus: Option<u64>,
    pub memory: Option<u64>,
    pub disk: Option<u64>,
}

impl Limits {
    pub fn is_any(&self) -> bool {
        self.cpus.is_some() | self.memory.is_some() | self.disk.is_some()
    }

    /// The lower of the two for each kind, where either is known.
    pub fn within(&self, most: &Limits) -> Limits {
        let lower = |one: Option<u64>, other: Option<u64>| one.into_iter().chain(other).min();
        Limits {
            cpus: lower(self.cpus, most.cpus),
            memory: lower(self.memory, most.memory),
            disk: lower(self.disk, most.disk),
        }
    }

    /// What a computer has is an odd number of bytes, and is said to the gigabyte once it is one.
    pub fn in_whole_gigabytes(self) -> Limits {
        let whole = |bytes: u64| match bytes >> 30 {
            0 => bytes,
            gigabytes => gigabytes << 30,
        };
        Limits {
            memory: self.memory.map(whole),
            disk: self.disk.map(whole),
            ..self
        }
    }
}

impl From<Share> for Limits {
    fn from(share: Share) -> Limits {
        Limits {
            cpus: share.cpu.map(u64::from),
            memory: share.memory,
            disk: share.disk,
        }
    }
}

/// What is in use of one computer, as it said last: none of what it doesn't measure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InUse {
    pub height: u64,
    /// The key its figures are kept by.
    pub computer: String,
    /// When it said so, by the clock.
    pub at: String,
    /// In hundredths.
    pub cpus: Option<u64>,
    pub memory: Option<u64>,
    /// Memory that holds files a run read, given back once something needs the room.
    pub files_read: Option<u64>,
    pub disk: Option<u64>,
}

impl From<&ComputerUse> for InUse {
    fn from(told: &ComputerUse) -> InUse {
        let is_idle = told.cpu_us.is_some() & told.runs.is_empty();
        InUse {
            height: told.at,
            computer: abi::hex(&told.computer),
            at: String::new(),
            cpus: told.cpus.or(is_idle.then_some(0)),
            memory: told.memory,
            files_read: told.files_read,
            disk: told.disk,
        }
    }
}

/// What one run that goes on uses now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Uses {
    /// In hundredths.
    pub cpus: Option<u64>,
    pub memory: Option<u64>,
}

/// What each of `told`'s runs uses, given to that run among `runs`.
pub fn given(told: &ComputerUse, runs: &mut [Run]) {
    for used in told.runs.iter().filter_map(|used| used.read()) {
        if let Some(run) = runs.iter_mut().find(|run| run.id == used.id) {
            run.uses = Uses {
                cpus: used.cpus,
                memory: used.memory,
            };
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum How {
    Passed,
    Failed,
    OutOfMemory,
    /// It never came to an end of its own: its computer was gone, or could not do what it asked.
    #[default]
    Unfinished,
    Cancelled,
}

/// How a run ended, what it used, and what it had it from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Past {
    pub how: How,
    pub took_ms: Option<u64>,
    pub cpu_us: Option<u64>,
    /// The most memory it held at once.
    pub memory: Option<u64>,
    /// How many other runs shared the computer with it on average, in hundredths.
    pub others: Option<u64>,
    pub limits: Limits,
}

impl Past {
    /// How many CPUs it kept at work on average, in hundredths.
    pub fn cpus(&self) -> Option<u64> {
        let (cpu_us, took_ms) = self.cpu_us.zip(self.took_ms)?;
        cpu_us.checked_div(took_ms.saturating_mul(10))
    }
}

impl From<&EndedRun> for Past {
    fn from(ended: &EndedRun) -> Past {
        let (how, memory) = match ended.outcome {
            Outcome::Passed => (How::Passed, ended.memory),
            Outcome::Failed => (How::Failed, ended.memory),
            Outcome::Cancelled => (How::Cancelled, ended.memory),
            Outcome::Errored if ended.ran_out_of_memory => {
                (How::OutOfMemory, ended.memory_most.or(ended.memory))
            }
            Outcome::Errored => (How::Unfinished, ended.memory),
        };
        let share = ended.share.as_ref().and_then(|share| share.read());
        Past {
            how,
            took_ms: ended.took_ms,
            cpu_us: ended.cpu_us,
            memory,
            others: ended.others,
            limits: share.map(Limits::from).unwrap_or_default(),
        }
    }
}

/// A run that ended, as compute remembers it: it keeps no command of one.
pub fn ended(node: &str, ended: EndedRun) -> Run {
    Run {
        id: ended.id,
        account: Some(ended.account),
        requester: String::new(),
        placed: Placed::Ended,
        height: ended.ended,
        since: String::new(),
        node: Some(node.to_owned()),
        uses: Uses::default(),
        past: Some(Past::from(&ended)),
        what: What {
            label: ended.label,
            toolchain: ended.toolchain,
            kept: Some(ended.keep),
            ..What::default()
        },
    }
}
