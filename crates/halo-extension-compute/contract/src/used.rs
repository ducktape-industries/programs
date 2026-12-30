//! What the network's runs use of the computers they run on: what a computer says of itself, and what
//! compute answers of each computer and of each run that ended there.
use abi::open::{Later, Open};
use abi::role::halo::Share;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

use crate::Outcome;

/// How many blocks a computer that runs something lets go by before it says again what is in use, and
/// the fewest a number of CPUs is an average over.
pub const TOLD_EVERY: u64 = 60;

/// How many of the runs that ended on a computer compute remembers what they used of.
pub const ENDED_KEPT: usize = 20;

/// What is in use of one computer, as its halo counts it: by everything this network runs there, and by
/// each run of compute. What the computer doesn't measure is none, never nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct InUse {
    /// The CPU time taken so far, in microseconds. It starts again from nothing as the halo does.
    pub cpu_us: Option<u64>,
    /// The bytes of memory that can't be given back, so without `files_read`.
    pub memory: Option<u64>,
    /// The bytes of memory that hold files a command read, given back once something needs them.
    pub files_read: Option<u64>,
    /// The bytes build caches keep.
    pub disk: Option<u64>,
    /// The bytes a run could still write, within what the computer's owner lets the network use.
    pub disk_room: Option<u64>,
    pub disk_free: Option<u64>,
    /// The runs it holds, one that ended just now too.
    pub runs: Vec<Open<RunInUse>>,
    /// The block of this computer's last word (`ComputerUse.at`) that was read before this one was counted.
    /// Two that are counted side by side land in either order, and this tells an earlier count from one
    /// that began again from nothing: both are lower than the last.
    pub after: Later<Option<u64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunInUse {
    pub id: u64,
    /// The block the run was handed to the computer at.
    pub assigned: u64,
    pub cpu_us: Option<u64>,
    pub memory: Option<u64>,
    pub files_read: Option<u64>,
    /// The most memory it held at once, the files it read among it.
    pub memory_most: Option<u64>,
    /// Whether the system ended a part of it because memory ran out.
    pub ran_out_of_memory: bool,
}

/// What the network uses of one computer that takes runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ComputerUse {
    pub node: Vec<u8>,
    /// The key the computer goes by in every figure, compute's too: `node`, or where it keeps a copy of
    /// the chain as well, the key of the node that does.
    pub computer: Vec<u8>,
    /// The block it was said in.
    pub at: u64,
    /// How many CPUs were at work, on average over the last minute or two, in hundredths: 1180 is 11.8.
    pub cpus: Option<u64>,
    /// All the CPU time used there while runs went on, since compute counts it, in microseconds. It only
    /// grows. None on a computer that doesn't measure it.
    pub cpu_us: Option<u64>,
    /// The bytes of memory that can't be given back, so without `files_read`.
    pub memory: Option<u64>,
    /// The bytes of memory that hold files a command read, given back once something needs them.
    pub files_read: Option<u64>,
    /// The bytes build caches keep.
    pub disk: Option<u64>,
    /// The bytes a run could still write, within what the computer's owner lets the network use.
    pub disk_room: Option<u64>,
    /// The runs that go on there.
    pub runs: Vec<Open<RunUse>>,
}

/// What one run uses now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunUse {
    pub id: u64,
    /// How many CPUs it kept at work, on average over the last minute or two, in hundredths.
    pub cpus: Option<u64>,
    pub cpu_us: Option<u64>,
    pub memory: Option<u64>,
    pub files_read: Option<u64>,
}

/// A run that ended on a computer: what it was, how it ended, what it used, and what it had it from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EndedRun {
    pub id: u64,
    pub account: AccountNumber,
    pub label: Option<String>,
    pub toolchain: Option<String>,
    /// The folder of files its log and outputs were kept to.
    pub keep: String,
    pub outcome: Outcome,
    /// Whether the system ended a part of it because memory ran out.
    pub ran_out_of_memory: bool,
    /// The blocks it was handed to the computer and ended in.
    pub assigned: u64,
    pub ended: u64,
    /// How long it was there, in milliseconds.
    pub took_ms: Option<u64>,
    pub cpu_us: Option<u64>,
    /// The most memory it was seen to hold, without the files it read. None for one that ended before
    /// its computer first looked.
    pub memory: Option<u64>,
    /// The most memory it held at once, the files it read among it.
    pub memory_most: Option<u64>,
    /// How many other runs shared the computer with it, on average, in hundredths.
    pub others: Option<u64>,
    /// How much of the computer its owner let the network use as the run ended, none of a kind without
    /// a limit. The run shared that with everything else the network ran there.
    pub share: Option<Open<Share>>,
}
