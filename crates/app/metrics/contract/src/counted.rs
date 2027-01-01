//! What the computers of the network count by themselves, for every program there is and by the names
//! its own code gives its ops, queries and tables: each is a figure of its own.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::ProgramId;

use crate::{Takes, Unit};

/// Whose count of the same thing is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Each computer counts itself: the figure is of the one that tells it.
    Its,
    /// Each computer counts what a program does on it: the figure is of the program's part there, so
    /// that one computer is told from another.
    OnIt,
    /// Each computer counts a part of the whole, so theirs are added up.
    Everyones,
    /// Every node counts the same blocks, so one of them tells it at a time.
    AnyOnes,
}

/// Which of a computer's two counts: each counts since it started itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Counter {
    Node,
    Halo,
}

macro_rules! counted {
    ($($tag:literal $counted:ident $name:literal $unit:ident $takes:ident $counter:ident $whose:ident $words:literal)*) => {
        /// A figure the computers count.
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
        )]
        #[borsh(use_discriminant = true)]
        #[repr(u8)]
        pub enum Counted {
            $(#[doc = $words] $counted = $tag,)*
        }

        impl Counted {
            pub const ALL: &'static [Counted] = &[$(Counted::$counted),*];

            pub const fn name(self) -> &'static str {
                match self { $(Counted::$counted => $name),* }
            }

            pub const fn unit(self) -> Unit {
                match self { $(Counted::$counted => Unit::$unit),* }
            }

            pub const fn takes(self) -> Takes {
                match self { $(Counted::$counted => Takes::$takes),* }
            }

            pub const fn counter(self) -> Counter {
                match self { $(Counted::$counted => Counter::$counter),* }
            }

            pub const fn whose(self) -> Whose {
                match self { $(Counted::$counted => Whose::$whose),* }
            }
        }
    };
}

counted! {
    0 BlockPace "blocks-a-minute" Count Mean Node AnyOnes "Blocks a minute, by the clock of the node that tells it: heights times 60000, for each ms."
    1 BlockBehind "behind-now" Microseconds Standing Node Its "How long ago the newest block its node has was made."
    2 BlockWork "work-a-block" Microseconds Spread Node Its "How long its node works on a block."
    3 SignedBehind "signed-behind" Count Standing Node AnyOnes "How many blocks a validator's signature is behind the newest."
    4 DiskFree "disk-free" Bytes Standing Halo Its "What is free on the disk it keeps the network's files on."
    5 BlobsKept "blobs-kept" Bytes Standing Node Its "What its node keeps of files, programs and other blobs."
    6 BlobsLeft "blobs-to-free" Bytes Standing Node Its "What its node keeps of blobs nobody uses any more."
    7 OpenAsks "asks-open" Count Standing Node Its "Requests its node is answering."
    8 BlockTime "block-time" Microseconds Growing Node AnyOnes "Time in blocks a program took."
    9 StateTime "state-time" Microseconds Growing Node AnyOnes "Of its time in blocks, the time reading and writing its rows."
    10 Stored "stored" Bytes Standing Node AnyOnes "What a program's rows take."
    11 Rows "rows" Count Standing Node AnyOnes "How many rows a program keeps."
    12 Ops "ops" Count Growing Node AnyOnes "Each op of a program: how many were carried out or refused."
    13 OpsRefused "ops-refused" Count Growing Node AnyOnes "Each op of a program: how many of them were refused."
    14 OpTime "op-time" Microseconds Spread Node AnyOnes "Each op of a program: how long one takes in a block."
    15 RowsAdded "rows-added" Count Growing Node AnyOnes "Each table of a program: rows that were not there before."
    16 RowsWritten "rows-written" Count Growing Node AnyOnes "Each table of a program: rows written, new or not."
    17 RowsDeleted "rows-deleted" Count Growing Node AnyOnes "Each table of a program: rows taken out."
    18 Queries "queries" Count Growing Node Everyones "Queries a program answered to people, agents and computers."
    19 QueriesCut "queries-cut-off" Count Growing Node Everyones "Queries of a program that used up all they may."
    20 QueryTime "query-time" Microseconds Spread Node Everyones "How long a program takes to answer one that no program asked."
    21 Memory "memory" Bytes Standing Node AnyOnes "The most memory one run of a program held since the node that tells it started."
    22 PlacedRuns "placed-runs" Count Growing Halo Everyones "Runs of a program's own code on the network's own computers it is placed on."
    23 PlacedRefused "placed-runs-refused" Count Growing Halo Everyones "Of those runs, the ones that ended refused."
    24 Links "links" Count Standing Halo Its "Other computers its halo is linked with, members of the network or not."
    25 LinksRelayed "links-relayed" Count Standing Halo Its "Of those, the ones it reaches only through a relay."
    26 LinksLost "links-lost" Count Growing Halo Its "Links to other computers that ended, the ones closed in order too."
    27 WriteTime "write-time" Microseconds Spread Halo Its "How long an op a program on it sent, and waited for, took to come back from a block."
    28 QueriesByName "queries-by-name" Count Growing Node Everyones "Each query of a program: how many were answered."
    29 QueryWork "query-work" Count Mean Node Everyones "Each query of a program: how much one takes to answer, in fuel."
    30 HaloBehind "halo-behind" Microseconds Since Halo Its "How long ago the newest block its halo knew was made, as what it told of itself came into a block."
    31 HaloStarted "halo-started" Microseconds Since Halo Its "How long ago its halo started."
    32 LinksBroken "links-broken" Count Growing Halo Its "Of the links that ended, those neither side let go."
    33 BytesReceived "bytes-received" Bytes Growing Halo Its "What came over its halo's links."
    34 BytesSent "bytes-sent" Bytes Growing Halo Its "What went over its halo's links."
    35 RoundTrip "round-trip" Microseconds Standing Halo Its "A round trip to the member of the network its halo goes through."
    36 HeadsBegun "blocks-followed-anew" Count Growing Halo Its "How many times its halo began to follow the blocks: once as it starts, and again each time they broke off."
    37 PlacedAsks "placed-asks" Count Growing Halo OnIt "Each thing a program asks of a computer it is placed on: how many were answered."
    38 PlacedAsksRefused "placed-asks-refused" Count Growing Halo OnIt "Of those, the ones answered with a refusal."
    39 PlacedAskTime "placed-ask-time" Microseconds Spread Halo OnIt "How long one took to be answered."
    40 PlacedAsksWaiting "placed-asks-waiting" Count Standing Halo OnIt "How many wait for their answer now."
    41 PlacedAskLongest "placed-ask-longest" Microseconds Standing Halo OnIt "How long the one that waits longest has waited by now."
    42 MemoryUsed "memory-used" Bytes Standing Halo Its "What its halo has in the computer's memory, its node too where both are one process. Builds and commands a program started there are others'."
    43 MemoryLeft "memory-left" Bytes Standing Halo Its "How much more that can take before a limit set for it there, or the end of the computer's memory, stops it."
}

/// One count, as the computer has it: what stands, or all there has been since it began to count; for
/// a mean, `per` is how many the total is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Count {
    pub of: Counted,
    pub total: u64,
    pub per: Option<u64>,
}

/// What a computer's node or halo counted, and since when it counts (ms, by its own clock): the same
/// moment means that its totals go on from those it told before.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Counts {
    pub began: u64,
    pub told: Vec<Told>,
}

/// What a computer counted of one thing: of itself, of a program, or of one part of it, an op, a query
/// or a table by the name the program's code gives it. A part of no program is another computer, by its
/// key in hex.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub program: Option<ProgramId>,
    pub part: Option<String>,
    pub counts: Vec<Count>,
}

/// How what one of the means told beside it is made of spreads: how many were how large, by the buckets of
/// `abi::spread`, lowest first. As its total, a bucket counts all there have been since the computer began
/// to count, and one that stands as it was told last is left out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spreads {
    pub of: Counted,
    pub program: Option<ProgramId>,
    pub part: Option<String>,
    pub buckets: Vec<(u16, u64)>,
}

/// What a computer counted, in one: what its node did, what its halo did, and how their means are made up.
/// It grows at its end.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tally {
    pub node: Option<Counts>,
    pub halo: Option<Counts>,
    pub spreads: Vec<Spreads>,
}

impl Told {
    pub fn itself(counts: Vec<Count>) -> Told {
        Told {
            program: None,
            part: None,
            counts,
        }
    }
}
