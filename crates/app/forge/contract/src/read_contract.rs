//! Read projections: paths and source text are bytes, exactly as Git
//! stores them.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use forge_trait::Revision;
use ownership_role::{Party, PolicyId};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct GitSignature {
    pub name: Vec<u8>,
    pub email: Vec<u8>,
    pub time: i64,
    pub offset_minutes: i16,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RepoCard {
    pub name: String,
    pub repo: crate::contract::Repo,
    pub branches: u64,
    pub tags: u64,
    pub open_changes: u64,
    pub head: Option<HeadCommit>,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeadCommit {
    pub oid: String,
    pub summary: String,
    pub author: GitSignature,
    pub checks: Checks,
    pub about: Option<String>,
}
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Checks {
    pub passed: u64,
    pub failed: u64,
    pub pending: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CommitInfo {
    pub oid: String,
    pub tree: String,
    pub parents: Vec<String>,
    pub author: GitSignature,
    pub committer: GitSignature,
    pub message: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum EntryKind {
    File,
    Executable,
    Symlink,
    Directory,
    Gitlink,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TreeInfo {
    pub name: Vec<u8>,
    pub oid: String,
    pub kind: EntryKind,
}
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct ByteRange {
    pub offset: u64,
    pub len: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Content {
    Text,
    Binary,
    Oversize,
    Gitlink,
}
/// One read of a `Lines` batch: the file at `path` in the commit, the tree or the tag of one `at`,
/// lines `first..=last`.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct LineRead {
    pub repo: String,
    pub at: String,
    pub path: Vec<u8>,
    pub first: u64,
    pub last: u64,
}
/// A file's lines `first..` as `Lines` answers them, with its blob and line count.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FileLines {
    pub blob: String,
    pub content: Content,
    pub total: u64,
    pub first: u64,
    pub lines: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BlobView {
    pub oid: String,
    pub size: u64,
    pub content: Content,
    pub range: ByteRange,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum FileStatus {
    Added,
    Deleted,
    Modified,
    ModeChanged,
    TypeChanged,
}
/// One-based start; an empty range names the preceding line (0 at the beginning).
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LineRange {
    pub start: u64,
    pub count: u64,
}
impl LineRange {
    fn first_line(&self) -> u64 {
        self.start + u64::from(self.count == 0)
    }

    pub fn piece(&self, lines_before: u64, count: u64) -> LineRange {
        let first_line = self.first_line() + lines_before;
        LineRange {
            start: first_line - u64::from(count == 0),
            count,
        }
    }

    fn continued_by(&self, next: &LineRange) -> bool {
        self.first_line() + self.count == next.first_line()
    }

    fn joined(&self, next: &LineRange) -> LineRange {
        let start = if self.count == 0 {
            next.start
        } else {
            self.start
        };
        LineRange {
            start,
            count: self.count + next.count,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum LineKind {
    Context,
    Added,
    Deleted,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum LineText {
    Utf8(String),
    Bytes(Vec<u8>),
}

impl LineText {
    pub fn of(bytes: &[u8]) -> Self {
        match core::str::from_utf8(bytes) {
            Ok(text) => Self::Utf8(text.to_owned()),
            Err(_) => Self::Bytes(bytes.to_vec()),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Utf8(text) => text.as_bytes(),
            Self::Bytes(bytes) => bytes,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_line: Option<u64>,
    pub new_line: Option<u64>,
    pub text: LineText,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DiffHunk {
    pub old: LineRange,
    pub new: LineRange,
    pub lines: Vec<DiffLine>,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FileDiff {
    pub old_path: Option<Vec<u8>>,
    pub new_path: Option<Vec<u8>>,
    pub status: FileStatus,
    pub old_oid: Option<String>,
    pub new_oid: Option<String>,
    pub old_kind: Option<EntryKind>,
    pub new_kind: Option<EntryKind>,
    pub old_size: u64,
    pub new_size: u64,
    pub content: Content,
    pub additions: u64,
    pub deletions: u64,
    pub hunks: Vec<DiffHunk>,
}
impl DiffHunk {
    fn continued_by(&self, next: &DiffHunk) -> bool {
        let old_continues = self.old.continued_by(&next.old);
        let new_continues = self.new.continued_by(&next.new);
        old_continues && new_continues
    }

    fn join(&mut self, next: DiffHunk) {
        self.old = self.old.joined(&next.old);
        self.new = self.new.joined(&next.new);
        self.lines.extend(next.lines);
    }
}

impl FileDiff {
    fn continued_by(&self, next: &FileDiff) -> bool {
        let same_paths = self.old_path == next.old_path && self.new_path == next.new_path;
        let same_blobs = self.old_oid == next.old_oid && self.new_oid == next.new_oid;
        same_paths && same_blobs
    }

    fn join(&mut self, next: FileDiff) {
        let mut hunks = next.hunks.into_iter();
        if let Some(first) = hunks.next() {
            match self.hunks.last_mut() {
                Some(last) if last.continued_by(&first) => last.join(first),
                _ => self.hunks.push(first),
            }
        }
        self.hunks.extend(hunks);
    }
}

pub fn join_diff_pages(files: &mut Vec<FileDiff>, more: Vec<FileDiff>) {
    let mut more = more.into_iter();
    if let Some(first) = more.next() {
        match files.last_mut() {
            Some(last) if last.continued_by(&first) => last.join(first),
            _ => files.push(first),
        }
    }
    files.extend(more);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Mergeability {
    UpToDate,
    FastForward,
    Diverged,
    Unrelated,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Comparison {
    pub from: String,
    pub into: String,
    pub base: Option<String>,
    pub ahead: u64,
    pub behind: u64,
    pub mergeability: Mergeability,
}

// One branch of a `Compares`: what it was asked as, and its comparison or why there is none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Compared {
    pub from: Revision,
    pub tally: Tally,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Tally {
    Counted(Comparison),
    Refused(String),
}

/// What a repository's policy lets an account do: push, or change its settings.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum Right {
    Push,
    Settings,
}

/// The ownership key an act on a repository answers to, and its row there; none where nothing
/// guards it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Guarded {
    pub key: Vec<u8>,
    pub record: Option<Record>,
}

/// Whose something of forge's is by the ownership role, and the policy that says who else may change it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Record {
    pub owner: Party,
    pub policy: PolicyId,
    pub kind: Option<String>,
}

/// What ownership told of an item handed to another owner before it told so by the trait `resource`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum KeyEvent {
    Transferred { key: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FolderFile {
    pub name: Vec<u8>,
    pub read: Open<FileRead>,
}

/// A file's text, or why there is none: it is not text, it is longer than `Bounds::blob_bytes`, or
/// both sides changed it and it does not merge.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum FileRead {
    Text(String),
    Binary,
    Oversize { size: u64 },
    Unmerged,
}
