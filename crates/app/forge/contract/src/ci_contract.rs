//! CI's wire: a workflow file run for one event, a check of one of its jobs, and what a check
//! needs and produced.
use ::program::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::contract::Principal;

/// Where a check stands; errored says its runner broke, not the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CiState {
    /// Offered to its runner: compute, or the accounts its job names.
    Queued,
    /// Its compute run or its claimant has it.
    Running,
    Passed,
    Failed,
    /// The runner or what it ran on broke.
    Errored,
    /// A newer push, dispatch, rerun or change head ended it.
    Superseded,
    /// A job it needs has not passed yet.
    Waiting,
    /// A job it needs ended other than passed.
    Skipped,
}

impl CiState {
    pub fn word(self) -> &'static str {
        match self {
            CiState::Queued => "queued",
            CiState::Running => "running",
            CiState::Passed => "passed",
            CiState::Failed => "failed",
            CiState::Errored => "errored",
            CiState::Superseded => "superseded",
            CiState::Waiting => "waiting",
            CiState::Skipped => "skipped",
        }
    }

    pub fn going(self) -> bool {
        matches!(self, CiState::Queued | CiState::Running | CiState::Waiting)
    }
}

/// A job as its workflow file states it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiJob {
    pub id: String,
    pub runs_on: Vec<String>,
    pub image: String,
    pub steps: Vec<String>,
    pub env: Vec<(String, String)>,
    pub inputs: Vec<CiInput>,
    pub needs: Vec<String>,
    pub runners: Vec<u64>,
}

/// A file of files placed at `path` before the steps run.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiInput {
    pub path: String,
    pub files: String,
}

/// What started a run.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum CiEvent {
    Push {
        reference: Vec<u8>,
    },
    Opened {
        n: u64,
    },
    Updated {
        n: u64,
    },
    Manual,
    Dispatch {
        event_type: String,
    },
    /// The squash change `n`'s merge line staged: only the jobs its repository requires.
    Merge {
        n: u64,
    },
}

/// One workflow file run for one event; `error` says why it queued no check.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiRun {
    pub id: u64,
    pub repo: String,
    pub commit: String,
    pub workflow: String,
    pub name: Option<String>,
    pub event: CiEvent,
    pub by: Option<Principal>,
    pub height: u64,
    pub error: Option<String>,
    pub notify: Option<String>,
}

/// The branch a run's commit is checked against, at the commit it held when the run started.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiTarget {
    pub branch: String,
    pub commit: String,
}

/// A commit of a forge repository placed at `path` before a job's steps run, read as its run started.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiForgeInput {
    pub path: String,
    pub repo: String,
    pub commit: String,
}

/// One attempt of one job of a run; `run_at` is its compute run's duck:// address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiCheck {
    pub id: u64,
    pub run: u64,
    pub repo: String,
    pub commit: String,
    pub workflow: String,
    pub attempt: u32,
    pub job: CiJob,
    pub state: CiState,
    pub claimant: Option<u64>,
    pub reporter: Option<Principal>,
    pub queued: u64,
    pub started: Option<u64>,
    pub finished: Option<u64>,
    pub summary: String,
    pub log: Option<String>,
    pub run_at: Option<String>,
}

/// A job a check needs, and the passed check of it that met the need.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiNeed {
    pub job: String,
    pub check: Option<u64>,
}

/// A file a check produced, at `path` under its outputs, by the blob that holds it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiOutput {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
}

/// What a check produced, and who said so.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CiOutputs {
    pub by: Principal,
    pub files: Vec<CiOutput>,
}
