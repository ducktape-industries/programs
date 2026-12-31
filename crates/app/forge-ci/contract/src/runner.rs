//! What forge-ci offers whoever runs its checks and what they answer: an account a job names reads its
//! offers with `Offered` and answers with the ops `Claim` and `Report`. A check whose job names none
//! goes to the network's `runner` as a run made of the same offer.
use ::program::BlobId;
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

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
    /// What its file has the runner told beside all this, a JSON object of words forge-ci doesn't know;
    /// empty where it says nothing.
    pub with: Later<String>,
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

/// One event of a check's run, the bytes the `pending` trait's `Event` is: this contract has an `Event`
/// of its own, and its schema names each type once.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunEvent {
    pub id: u64,
    pub seq: u64,
    pub data: Vec<u8>,
}

/// A file a check produced, at `path` under its outputs, by the blob that holds it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CheckOutput {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
}
