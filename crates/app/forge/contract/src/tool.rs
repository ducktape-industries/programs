//! What the forge_* tools send: each tool's arguments as text, and what a write tool answers.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use text_reads::edits::EditArg;
use text_reads::sought::Mode;

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum ToolOp {
    ChangeOpen {
        repo: String,
        from: String,
        into: String,
        title: String,
        body: Option<String>,
        reviewers: Option<Vec<u64>>,
    },
    ChangeComment {
        repo: String,
        number: u64,
        body: String,
    },
    ChangeClose {
        repo: String,
        number: u64,
    },
    Commit(CommitArgs),
    Comment(CommentArgs),
}

impl ToolOp {
    pub fn repo(&self) -> &str {
        match self {
            ToolOp::ChangeOpen { repo, .. }
            | ToolOp::ChangeComment { repo, .. }
            | ToolOp::ChangeClose { repo, .. } => repo,
            ToolOp::Commit(args) => &args.repo,
            ToolOp::Comment(args) => &args.repo,
        }
    }
}

/// A comment on a change: on it as a whole, or at one line of `path` as the change leaves it,
/// where `line` is that line's own words, found once in the file.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct CommentArgs {
    pub repo: String,
    pub number: u64,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolSaid {
    pub json: String,
    pub number: Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ReposArgs {
    pub cursor: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct LogArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct TreeArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub path: Option<String>,
    pub cursor: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ReadArgs {
    pub repo: String,
    pub id: Option<String>,
    pub rev: Option<String>,
    pub path: Option<String>,
    pub offset: Option<u64>,
    pub length: Option<u64>,
    pub lines: Option<(u64, u64)>,
    pub symbol: Option<String>,
    pub symbols: Option<bool>,
    pub heading: Option<String>,
    pub whole: Option<bool>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ChangesArgs {
    pub repo: String,
    pub state: Option<String>,
    pub cursor: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ChangeArgs {
    pub repo: String,
    pub number: u64,
    pub cursor: Option<String>,
    pub limit: Option<u64>,
    pub whole: Option<bool>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct FindArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub prefix: Option<String>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct GrepArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub pattern: Option<String>,
    pub patterns: Option<Vec<String>>,
    pub ignore_case: Option<bool>,
    pub prefix: Option<String>,
    pub glob: Option<String>,
    pub exclude: Option<String>,
    pub mode: Option<Mode>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum ToolQuery {
    Repos(ReposArgs),
    Log(LogArgs),
    Tree(TreeArgs),
    Read(ReadArgs),
    Find(FindArgs),
    Grep(GrepArgs),
    Changes(ChangesArgs),
    Change(ChangeArgs),
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct CommitArgs {
    pub repo: String,
    pub branch: Option<String>,
    pub from: Option<String>,
    pub merge: Option<String>,
    pub files: Vec<FileArg>,
    pub remove: Option<Vec<String>>,
    pub message: String,
    pub base: Option<String>,
    pub snapshot: Option<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct CopyArg {
    pub repo: Option<String>,
    pub rev: Option<String>,
    pub path: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct FileArg {
    pub path: String,
    pub content: Option<String>,
    pub source: Option<String>,
    pub executable: Option<bool>,
    pub edits: Option<Vec<EditArg>>,
    pub copy: Option<CopyArg>,
    pub blob: Option<String>,
}
