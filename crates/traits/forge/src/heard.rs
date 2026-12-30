//! What the program that keeps the code announces of its repositories, as the bytes a subscriber
//! hears and a step of a task keeps. Every variant and field stays readable for good.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Principal;

/// A place in a repository's history.
#[derive(
    Clone, Debug, PartialEq, PartialOrd, Ord, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum Revision {
    Ref(Vec<u8>),
    Oid(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Verdict {
    Approve,
    RequestChanges,
    Comment,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[repr(u8)]
#[borsh(use_discriminant = true)]
pub enum Watched {
    Moved {
        repo: String,
        reference: Vec<u8>,
        old: Option<String>,
        new: Option<String>,
        by: Option<Principal>,
    },
    Opened {
        repo: String,
        n: u64,
        from: Revision,
        into: Vec<u8>,
        head: String,
        by: Principal,
    },
    Closed {
        repo: String,
        n: u64,
        by: Principal,
    } = 3,
    Merged {
        repo: String,
        n: u64,
        oid: String,
        by: Principal,
    },
    Reviewed {
        repo: String,
        n: u64,
        id: u64,
        verdict: Verdict,
        by: Principal,
    },
    Dispatched {
        repo: String,
        event_type: String,
        payload: Vec<u8>,
        commit: String,
        by: Principal,
    } = 7,
    Status {
        repo: String,
        commit: String,
        status: CommitStatus,
    },
    Edited {
        repo: String,
        n: u64,
        asked: Vec<Principal>,
        by: Option<Principal>,
    },
    Head {
        repo: String,
        n: u64,
        head: String,
        by: Option<Principal>,
    },
    /// The squash of change n, front of into's merge line, built on into's head as commit.
    Staged {
        repo: String,
        n: u64,
        into: Vec<u8>,
        commit: String,
    },
    /// Change n left into's merge line without landing, and why.
    Left {
        repo: String,
        n: u64,
        into: Vec<u8>,
        reason: String,
    },
}

/// How a check of a commit stands: errored where the checker or what it runs on broke.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CheckState {
    Pending,
    Passed,
    Failed,
    Errored,
    /// A newer run took its place: `by` is the commit that run checks, none when nothing did.
    Superseded {
        by: Option<String>,
    },
}

impl CheckState {
    pub fn word(&self) -> &'static str {
        match self {
            CheckState::Pending => "pending",
            CheckState::Passed => "passed",
            CheckState::Failed => "failed",
            CheckState::Errored => "errored",
            CheckState::Superseded { .. } => "superseded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CommitStatus {
    pub reporter: Principal,
    pub context: String,
    pub state: CheckState,
    pub url: Option<String>,
    pub height: u64,
}
