//! What forge-ci asks of whoever runs its checks and what a runner answers, one contract for all:
//! an account a job names reads its offers with `Offered`, the program its params name is called
//! with `deliver ++ borsh(Asked)`, and both answer with the ops `Claim` and `Report`.
use ::program::{BlobId, ProgramId};
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// The program that runs a check whose job names no account, and the bytes put before each `Asked`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Runner {
    pub program: ProgramId,
    pub deliver: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asked {
    Offered(Open<CheckOffer>),
    /// Stop the check: whatever it reports now is refused. `at` is what its claim said, if any.
    Withdrawn {
        check: u64,
        at: Option<String>,
    },
}

/// A check whole: all a runner needs to run it, with nothing left to ask ci.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CheckOffer {
    pub check: u64,
    pub repo: String,
    pub commit: String,
    pub workflow: String,
    pub job: String,
    pub attempt: u32,
    pub runs_on: Vec<String>,
    pub toolchain: Option<String>,
    pub folder: String,
    pub steps: Vec<String>,
    pub env: Vec<(String, String)>,
    pub inputs: Vec<Input>,
    pub keep: String,
    pub outputs: Keep,
    pub cache: Cache,
    pub ahead: bool,
    pub first: Later<bool>,
}

/// What is placed at `path` of the work tree before the steps run.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Input {
    pub path: String,
    pub from: From,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum From {
    Forge {
        repo: String,
        commit: String,
        depth: u64,
        beside: Option<Branch>,
    },
    Files {
        path: String,
    },
    Blob(BlobId),
}

/// The branch a checkout is compared with, so its steps can name it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Branch {
    pub name: String,
    pub commit: String,
    pub depth: u64,
}

/// Where the files a check leaves under `$OUT` go.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Keep {
    /// Under `out` beside its log, and named in no report.
    Files,
    /// Each a blob of this kind, named in its report.
    Blobs { kind: Option<String> },
}

/// The line of build state a check starts from, and whether a pass writes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Cache {
    pub line: String,
    pub writes: bool,
}

/// How a runner says a check ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Ended {
    Passed,
    Failed,
    /// The runner or what it runs on broke, not the code.
    Errored,
    Superseded,
}

/// A file a check produced, at `path` under its outputs, by the blob that holds it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CheckOutput {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
}
