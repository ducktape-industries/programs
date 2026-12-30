//! The `files` trait: one tree of files that the whole network shares, where each commit makes a
//! snapshot. A program puts files there and takes them away, sees what stands at a path, and reads
//! what a file holds, whichever program keeps the tree. What a file holds is a list of blobs, each
//! `BLOB_SIZE` bytes but the last, so a program passes a large file on by its blobs.
//!
//! No block reads what a file holds: a query asks `read_here`, an op `read_all`.
use std::collections::BTreeMap;
use std::str::FromStr;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask, ask_outside, filled_by, filler, wait, wait_as, wanted_of};
use program::{
    AccountNumber, Ctx, Error, ExecCtx, HashKind, MessageId, ProgramId, QueryCtx, code, corrupt,
    invalid, not_found, stale, unexpected_reply, wrong_state,
};
pub use store::{PageRequest, PageResponse};

pub use blob::parts::{KIND as BLOB_KIND, SIZE as BLOB_SIZE};
pub use program::BlobId;

program::within!("files");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Whether a path may hold `name` between two of its slashes.
pub fn names_a_segment(name: &str) -> bool {
    let navigates = matches!(name, "" | "." | "..");
    !navigates && !name.contains(['/', '\0'])
}

/// How many bytes each blob of a file of `size` holds, in order.
pub fn blob_lengths(size: u64) -> impl Iterator<Item = u64> {
    (0..size.div_ceil(BLOB_SIZE)).map(move |at| (size - at * BLOB_SIZE).min(BLOB_SIZE))
}

/// In a file's meta, the message it was put for, which may take it away again.
pub const PUT_FOR: &str = "source.message";
/// In a file's meta, the program its uploader lets take it out again: where a program's root keeps
/// the file to whoever put it, that program may write it too.
pub const TAKEN_OUT_BY: &str = "source.taken-out-by";

/// One state of the whole tree, made by a commit. A file's own id is another thing, and does not
/// stand in for it.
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
pub struct Snapshot(BlobId);

impl Snapshot {
    /// The snapshot an id names that a program kept or a person wrote: the files program refuses
    /// one it never made.
    pub const fn named(id: BlobId) -> Snapshot {
        Snapshot(id)
    }

    pub fn id(self) -> BlobId {
        self.0
    }
}

impl FromStr for Snapshot {
    type Err = Error;

    fn from_str(text: &str) -> Result<Snapshot, Error> {
        let digits = text.as_bytes();
        let is_a_digest = digits.len() == 64 && digits.iter().all(u8::is_ascii_hexdigit);
        let digest = is_a_digest.then(|| {
            std::array::from_fn(|at| {
                let digit = |at: usize| char::from(digits[at]).to_digit(16).unwrap_or(0) as u8;
                digit(2 * at) << 4 | digit(2 * at + 1)
            })
        });
        digest
            .map(|digest| Snapshot(BlobId::Sha256(digest)))
            .ok_or_else(|| invalid("a snapshot is 64 hex digits"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Node {
    File { file: BlobId, size: u64, exec: bool },
    Dir { tree: BlobId, entries: u64 },
    Symlink { target: String },
}

impl Node {
    pub fn kind(&self) -> &'static str {
        match self {
            Node::File { .. } => "file",
            Node::Dir { .. } => "dir",
            Node::Symlink { .. } => "symlink",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EntryInfo {
    pub path: String,
    pub node: Node,
    pub meta: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Change {
    /// Writes a file whole, making the folders above it that are not there. The network holds its
    /// blobs already.
    Put {
        path: String,
        exec: bool,
        meta: BTreeMap<String, String>,
        size: u64,
        blobs: Vec<BlobId>,
    } = 0,
    Remove {
        path: String,
    } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Commit {
    /// The snapshot the changes were made from: refused where a path they touch changed since. With
    /// none, they only make what is not there.
    pub base: Option<Snapshot>,
    pub message: String,
    pub changes: Vec<Change>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Makes one snapshot of the changes, all or none, as whoever sends it, and answers it.
    Commit(crate::Commit) = 0,
    /// Puts a guard on a path, the sender's own from then on: ownership says who writes there and
    /// beneath it, by the guard's item ([`Guard`]).
    Guard { path: String } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// What stands in a folder itself.
    In(String) = 0,
    /// Every path that starts with this, however deep.
    Beneath(String) = 1,
    /// Every file whose name ends in a dot and this, the newest made first, as they stand now: refused
    /// at an earlier snapshot.
    WithExtension(String) = 2,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What stands at a path, through its links, and the snapshot that says so.
    #[ask(Reply::Stood(Stood))]
    Stat { path: String, at: Option<Snapshot> } = 0,
    #[ask(Reply::Listed(PageResponse<EntryInfo>))]
    List {
        which: Which,
        at: Option<Snapshot>,
        page: PageRequest,
    } = 1,
    /// What a file holds from an offset, as much as one answer carries. Refused in a block.
    #[ask(Reply::Contents(Contents))]
    Read {
        path: String,
        at: Option<Snapshot>,
        offset: u64,
    } = 2,
    /// The blobs that hold a file, by the file's own id. An op may ask it.
    #[ask(Reply::Held(Option<crate::Held>))]
    Held { file: BlobId } = 3,
    /// The newest snapshot in which what stands at a path changed.
    #[ask(Reply::Changed(Option<Snapshot>))]
    Changed { path: String } = 4,
    /// The most bytes a new file holds on this network.
    #[ask(Reply::Limit(Option<u64>))]
    Limit = 5,
    /// `Stat` of what stands now, answered `Stood` with the newest snapshot in which anything on the
    /// path's way changed. Whoever keeps the question standing is answered again as that way changes,
    /// and never for a commit elsewhere, which `Stat` tells by the snapshot it names.
    #[ask(Reply::Stood(Stood))]
    Stands { path: String } = 6,
    /// What an op, as the program itself takes it, leaves at which paths, so that whoever sends one
    /// for somebody sees first what it writes. Nothing for an op that writes no file, that the
    /// program would refuse, or that it does not read.
    #[ask(Reply::Leaves(Vec<Left>))]
    Leaves { op: Vec<u8> } = 7,
    /// Whether a query, as the program itself takes it, asks what files hold, so that an op asks it
    /// outside the block. Not so for one the program does not read.
    #[ask(Reply::ReadsContents(bool))]
    ReadsContents { query: Vec<u8> } = 8,
    /// The folder that is an account's own, whatever the account is called later. None where the
    /// tree keeps no such folders, or for no such account.
    #[ask(Reply::Home(Option<String>))]
    Home { account: AccountNumber } = 9,
    /// What a file begins with, `len` bytes at most, such as those its format is told by. Refused in a
    /// block.
    #[ask(Reply::Contents(Contents))]
    Begins {
        path: String,
        at: Option<Snapshot>,
        len: u64,
    } = 10,
    #[ask(Reply::Guards(crate::Guards))]
    Guards { path: String } = 11,
}

/// What an op leaves at a path, past any link it writes through.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Left {
    pub path: String,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum What {
    /// All of the file, where the op itself carries its text.
    Text(String) = 0,
    /// The blobs that hold it, which the op names.
    Blobs(Vec<BlobId>) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stood {
    /// None before the first commit.
    pub snapshot: Option<Snapshot>,
    pub entry: Option<EntryInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Contents {
    pub snapshot: Snapshot,
    pub bytes: Vec<u8>,
    /// Whether the file ends with these bytes.
    pub ends: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Piece {
    pub blob: BlobId,
    pub len: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub size: u64,
    pub meta: BTreeMap<String, String>,
    pub pieces: Vec<Piece>,
    /// Whether its bytes open only with a key that some hold.
    pub sealed: bool,
}

impl Held {
    pub fn blobs(&self) -> Vec<BlobId> {
        self.pieces.iter().map(|piece| piece.blob).collect()
    }

    /// Whether `bytes` are what the file holds, told by the ids of its blobs.
    pub fn is_of(&self, ctx: &QueryCtx, bytes: &[u8]) -> Result<bool, Error> {
        let pieces = bytes.chunks(BLOB_SIZE as usize);
        let as_long = self.size == bytes.len() as u64 && self.pieces.len() == pieces.len();
        if !as_long {
            return Ok(false);
        }
        for (kept, piece) in self.pieces.iter().zip(pieces) {
            let framed = blob::frame(BLOB_KIND, piece).map_err(program::kernel::error_from)?;
            if kept.blob != BlobId::Sha256(ctx.sha256(framed)) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// A guard on a path, and the key of its item in ownership, whose policy says who writes there and
/// beneath it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Guard {
    pub path: String,
    pub item: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Guards {
    /// The one that a path has or would have of its own.
    pub own: Guard,
    /// The one that counts for it now, its own or the nearest above it; none where anyone writes.
    pub counts: Option<Guard>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Stood(Stood) = 0,
    Listed(PageResponse<EntryInfo>) = 1,
    Contents(Contents) = 2,
    Held(Option<Held>) = 3,
    Changed(Option<Snapshot>) = 4,
    /// None where a file may be any length.
    Limit(Option<u64>) = 5,
    Leaves(Vec<Left>) = 6,
    ReadsContents(bool) = 7,
    Home(Option<String>) = 8,
    Guards(Guards) = 9,
}

pub trait Files {
    /// Commits as the sender, whom the paths' own write rules judge.
    fn commit(ctx: &ExecCtx, commit: Commit) -> Result<BlobId, Error>;

    fn guard(ctx: &ExecCtx, path: String) -> Result<(), Error>;

    fn stat(ctx: &QueryCtx, path: &str, at: Option<Snapshot>) -> Result<Stood, Error>;

    /// By the newest snapshot, as by default, where no more is kept of when a path changed.
    fn stands(ctx: &QueryCtx, path: &str) -> Result<Stood, Error> {
        Self::stat(ctx, path, None)
    }

    fn list(
        ctx: &QueryCtx,
        which: Which,
        at: Option<Snapshot>,
        page: PageRequest,
    ) -> Result<PageResponse<EntryInfo>, Error>;

    fn read(
        ctx: &QueryCtx,
        path: &str,
        at: Option<Snapshot>,
        offset: u64,
    ) -> Result<Contents, Error>;

    fn held(ctx: &QueryCtx, file: BlobId) -> Result<Option<Held>, Error>;

    fn changed(ctx: &QueryCtx, path: &str) -> Result<Option<BlobId>, Error>;

    /// None, as by default, where a file may be any length.
    fn limit(_: &QueryCtx) -> Result<Option<u64>, Error> {
        Ok(None)
    }

    fn leaves(ctx: &QueryCtx, op: &[u8]) -> Result<Vec<Left>, Error>;

    fn reads_contents(ctx: &QueryCtx, query: &[u8]) -> Result<bool, Error>;

    fn home(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<String>, Error>;

    fn guards(ctx: &QueryCtx, path: &str) -> Result<Guards, Error>;
}

pub fn take<F: Files>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Commit(commit) => {
            let snapshot = F::commit(ctx, commit).map(Snapshot)?;
            ctx.set_return_data(abi::encode(&snapshot));
            Ok(())
        }
        Op::Guard { path } => F::guard(ctx, path),
    }
}

pub fn answer<F: Files>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Stat { path, at } => F::stat(ctx, &path, at).map(Reply::Stood),
        Query::List { which, at, page } => F::list(ctx, which, at, page).map(Reply::Listed),
        Query::Read { path, at, offset } => F::read(ctx, &path, at, offset).map(Reply::Contents),
        Query::Held { file } => F::held(ctx, file).map(Reply::Held),
        Query::Changed { path } => {
            let changed = F::changed(ctx, &path)?;
            Ok(Reply::Changed(changed.map(Snapshot)))
        }
        Query::Limit => F::limit(ctx).map(Reply::Limit),
        Query::Stands { path } => F::stands(ctx, &path).map(Reply::Stood),
        Query::Leaves { op } => F::leaves(ctx, &op).map(Reply::Leaves),
        Query::ReadsContents { query } => F::reads_contents(ctx, &query).map(Reply::ReadsContents),
        Query::Home { account } => F::home(ctx, account).map(Reply::Home),
        Query::Begins { path, at, len } => {
            let mut contents = F::read(ctx, &path, at, 0)?;
            let len = usize::try_from(len).unwrap_or(usize::MAX);
            contents.ends &= contents.bytes.len() <= len;
            contents.bytes.truncate(len);
            Ok(Reply::Contents(contents))
        }
        Query::Guards { path } => F::guards(ctx, &path).map(Reply::Guards),
    }
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

/// The address of what stands at a path, as a link names it.
pub fn link(ctx: &QueryCtx, path: &str) -> Option<String> {
    let segments: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
    ducklink::path(&seated(ctx)?, &segments)
}

fn snapshot_of(answer: &[u8]) -> Result<Snapshot, Error> {
    abi::decode(answer).map_err(program::kernel::error_from)
}

/// Commits and waits for the snapshot it made.
pub async fn commit(ctx: &Ctx, commit: Commit) -> Result<Snapshot, Error> {
    snapshot_of(&wait(ctx, &Op::Commit(commit)).await?)
}

/// The same, as an account whose program calls.
pub async fn commit_as(
    ctx: &Ctx,
    account: AccountNumber,
    commit: Commit,
) -> Result<Snapshot, Error> {
    snapshot_of(&wait_as(ctx, account, &Op::Commit(commit)).await?)
}

/// Commits, and has the snapshot or the refusal come to the caller's own `reply`, which reads it
/// with `committed`.
pub fn try_commit(ctx: &ExecCtx, commit: Commit) -> Result<MessageId, Error> {
    let files = filler::<Op>(ctx)?;
    Ok(wanted_of(ctx, files, &Op::Commit(commit)))
}

pub fn committed(answer: &[u8]) -> Result<Snapshot, Error> {
    snapshot_of(answer)
}

/// Puts bytes on the network as the blobs a file of them holds, each held on a line beneath `line`
/// until the caller releases it, once a commit names them.
pub fn put_blobs(ctx: &ExecCtx, line: &[u8], bytes: &[u8]) -> Result<Vec<BlobId>, Error> {
    ctx.blob_unread(BLOB_KIND);
    let pieces = bytes.chunks(BLOB_SIZE as usize).zip(0u64..);
    pieces
        .map(|(piece, at)| {
            let line = [line, &at.to_be_bytes()].concat();
            ctx.blob_put_on(HashKind::Sha256, BLOB_KIND, piece, line)
        })
        .collect()
}

fn unread(ctx: &QueryCtx, asked: &str, reply: &Reply) -> Error {
    unexpected_reply(&seated(ctx).unwrap_or_default(), asked, reply)
}

pub fn stood(ctx: &QueryCtx, path: &str, at: Option<Snapshot>) -> Result<Stood, Error> {
    let path = path.to_owned();
    match ask::<Op>(ctx, &Query::Stat { path, at })? {
        Reply::Stood(stood) => Ok(stood),
        other => Err(unread(ctx, "Stat", &other)),
    }
}

/// What stands at a path now, and a snapshot it stands so in. A files program from before the
/// question answers its newest.
pub fn stands(ctx: &QueryCtx, path: &str) -> Result<Stood, Error> {
    let asked = Query::Stands {
        path: path.to_owned(),
    };
    match ask::<Op>(ctx, &asked) {
        Ok(Reply::Stood(stood)) => Ok(stood),
        Ok(other) => Err(unread(ctx, "Stands", &other)),
        Err(refused) if refused.code == code::UNSUPPORTED => stood(ctx, path, None),
        Err(refused) => Err(refused),
    }
}

fn stood_at(ctx: &QueryCtx, path: &str, at: Option<Snapshot>) -> Result<Stood, Error> {
    match at {
        Some(_) => stood(ctx, path, at),
        None => stands(ctx, path),
    }
}

pub fn stat(ctx: &QueryCtx, path: &str, at: Option<Snapshot>) -> Result<Option<EntryInfo>, Error> {
    Ok(stood_at(ctx, path, at)?.entry)
}

/// The snapshot named, else the newest.
pub fn resolved(ctx: &QueryCtx, at: Option<Snapshot>) -> Result<Option<Snapshot>, Error> {
    match at {
        Some(at) => Ok(Some(at)),
        None => Ok(stood(ctx, "/", None)?.snapshot),
    }
}

/// The file a path names, through its links, and the snapshot that says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub snapshot: Snapshot,
    pub file: BlobId,
}

pub fn file_at(ctx: &QueryCtx, path: &str, at: Option<Snapshot>) -> Result<Option<Found>, Error> {
    let Stood { snapshot, entry } = stood_at(ctx, path, at)?;
    let file = entry.and_then(|entry| match entry.node {
        Node::File { file, .. } => Some(file),
        Node::Dir { .. } | Node::Symlink { .. } => None,
    });
    let found = snapshot.zip(file);
    Ok(found.map(|(snapshot, file)| Found { snapshot, file }))
}

/// A file's first bytes, `len` of them where it has as many.
pub fn begins(
    ctx: &QueryCtx,
    path: &str,
    at: Option<Snapshot>,
    len: u64,
) -> Result<Vec<u8>, Error> {
    let path = path.to_owned();
    match ask::<Op>(ctx, &Query::Begins { path, at, len })? {
        Reply::Contents(contents) => Ok(contents.bytes),
        other => Err(unread(ctx, "Begins", &other)),
    }
}

pub fn held(ctx: &QueryCtx, file: BlobId) -> Result<Option<Held>, Error> {
    match ask::<Op>(ctx, &Query::Held { file })? {
        Reply::Held(held) => Ok(held),
        other => Err(unread(ctx, "Held", &other)),
    }
}

/// The blobs of a file the caller knows to be there.
pub fn blobs(ctx: &QueryCtx, file: BlobId) -> Result<Vec<BlobId>, Error> {
    let held = held(ctx, file)?;
    let held = held.ok_or_else(|| not_found("the network holds no such file"))?;
    Ok(held.blobs())
}

/// The most bytes a new file holds on this network, which a file kept outside the tree keeps to as
/// well; none where it may be any length.
pub fn limit(ctx: &QueryCtx) -> Result<Option<u64>, Error> {
    match ask::<Op>(ctx, &Query::Limit)? {
        Reply::Limit(most) => Ok(most),
        other => Err(unread(ctx, "Limit", &other)),
    }
}

pub fn leaves(ctx: &QueryCtx, op: &[u8]) -> Result<Vec<Left>, Error> {
    let op = op.to_vec();
    match ask::<Op>(ctx, &Query::Leaves { op })? {
        Reply::Leaves(left) => Ok(left),
        other => Err(unread(ctx, "Leaves", &other)),
    }
}

pub fn reads_contents(ctx: &QueryCtx, query: &[u8]) -> Result<bool, Error> {
    let query = query.to_vec();
    match ask::<Op>(ctx, &Query::ReadsContents { query })? {
        Reply::ReadsContents(reads) => Ok(reads),
        other => Err(unread(ctx, "ReadsContents", &other)),
    }
}

pub fn home(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<String>, Error> {
    match ask::<Op>(ctx, &Query::Home { account })? {
        Reply::Home(home) => Ok(home),
        other => Err(unread(ctx, "Home", &other)),
    }
}

pub fn listed(ctx: &QueryCtx, which: Which, at: Option<Snapshot>) -> Result<Vec<EntryInfo>, Error> {
    let mut entries = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let which = which.clone();
        let listed = match ask::<Op>(ctx, &Query::List { which, at, page })? {
            Reply::Listed(listed) => listed,
            other => return Err(unread(ctx, "List", &other)),
        };
        entries.extend(listed.items);
        let Some(after) = listed.next else {
            return Ok(entries);
        };
        page = PageRequest {
            after: Some(after),
            ..PageRequest::every()
        };
    }
}

fn is_file(ctx: &QueryCtx, file: BlobId, bytes: &[u8]) -> Result<bool, Error> {
    let held = held(ctx, file)?;
    let held = held.ok_or_else(|| not_found("the network holds no such file"))?;
    held.is_of(ctx, bytes)
}

// adds what was answered of a file to `bytes`, and says whether that was its end
fn ended(
    ctx: &QueryCtx,
    path: &str,
    bytes: &mut Vec<u8>,
    answered: Reply,
) -> Result<(Snapshot, bool), Error> {
    let Reply::Contents(contents) = answered else {
        return Err(unread(ctx, "Read", &answered));
    };
    let stalled = contents.bytes.is_empty() && !contents.ends;
    if stalled {
        return Err(corrupt(
            "file",
            path.as_bytes(),
            "no bytes were answered before the end of the file",
        ));
    }
    bytes.extend(contents.bytes);
    Ok((contents.snapshot, contents.ends))
}

fn read_from(path: &str, at: Option<Snapshot>, offset: usize) -> Query {
    Query::Read {
        path: path.to_owned(),
        at,
        offset: offset as u64,
    }
}

/// What the file at a path held in a snapshot from an offset, as much as one answer carries, for a
/// query that passes a file on part by part.
pub fn read_part(ctx: &QueryCtx, path: &str, at: Snapshot, offset: u64) -> Result<Contents, Error> {
    let read = Query::Read {
        path: path.to_owned(),
        at: Some(at),
        offset,
    };
    match ask::<Op>(ctx, &read)? {
        Reply::Contents(contents) => Ok(contents),
        reply => Err(unread(ctx, "Read", &reply)),
    }
}

/// Every byte of the file at a path and the snapshot they are of, for a query: an op asks
/// `read_all`.
pub fn read_here(
    ctx: &QueryCtx,
    path: &str,
    at: Option<Snapshot>,
) -> Result<(Snapshot, Vec<u8>), Error> {
    let reads_a_file_in_a_block = ctx.in_op() && file_at(ctx, path, at)?.is_some();
    if reads_a_file_in_a_block {
        return Err(wrong_state(format!(
            "{path} is a file, and what a file holds is read outside the block"
        )));
    }
    let mut bytes = Vec::new();
    let mut at = at;
    loop {
        let answered = ask::<Op>(ctx, &read_from(path, at, bytes.len()))?;
        let (snapshot, whole) = ended(ctx, path, &mut bytes, answered)?;
        if whole {
            return Ok((snapshot, bytes));
        }
        at = Some(snapshot);
    }
}

/// What a path names as its bytes arrive: the file, and its bytes or why they did not read.
pub struct Newest {
    pub found: Found,
    pub bytes: Result<Vec<u8>, Error>,
}

/// The file a path names now, read outside the block; a file that changed meanwhile is read as it is
/// by then. None where the path names no file.
pub async fn read_newest(ctx: &Ctx, path: &str) -> Result<Option<Newest>, Error> {
    let mut named = file_at(ctx, path, None)?;
    while let Some(found) = named {
        let bytes = read_outside(ctx, path, found).await;
        named = file_at(ctx, path, None)?;
        let still_named = named.is_some_and(|now| now.file == found.file);
        if still_named {
            return Ok(Some(Newest { found, bytes }));
        }
    }
    Ok(None)
}

/// `read_here`, for an op: the file is read outside the block, at the newest snapshot (`at` none)
/// as `read_newest` reads it.
pub async fn read_all(
    ctx: &Ctx,
    path: &str,
    at: Option<Snapshot>,
) -> Result<(Snapshot, Vec<u8>), Error> {
    let Some(at) = at else {
        return match read_newest(ctx, path).await? {
            Some(newest) => Ok((newest.found.snapshot, newest.bytes?)),
            None => read_here(ctx, path, None),
        };
    };
    let Some(found) = file_at(ctx, path, Some(at))? else {
        return read_here(ctx, path, Some(at));
    };
    let bytes = read_found(ctx, path, found).await?;
    Ok((found.snapshot, bytes))
}

/// What a file holds whose place is known already, as a list says it.
pub async fn read_found(ctx: &Ctx, path: &str, found: Found) -> Result<Vec<u8>, Error> {
    let read = read_outside(ctx, path, found).await;
    read.map_err(|error| moved(ctx, path, found.file, error))
}

// why a file of a snapshot did not read: its bytes may go once its path changes
fn moved(ctx: &QueryCtx, path: &str, file: BlobId, error: Error) -> Error {
    match file_at(ctx, path, None) {
        Ok(now) if now.is_none_or(|now| now.file != file) => stale(format!(
            "{path} changed while it was read, and only what a path holds now is kept: read it again"
        )),
        _ => error,
    }
}

// every byte of a file at a path of a snapshot, as one validator answers them outside the block:
// refused where they are not the file's
async fn read_outside(ctx: &Ctx, path: &str, found: Found) -> Result<Vec<u8>, Error> {
    let Found { snapshot, file } = found;
    let mut bytes = Vec::new();
    loop {
        let query = read_from(path, Some(snapshot), bytes.len());
        let answered = ask_outside::<Op>(ctx, &query).await?;
        let (_, whole) = ended(ctx, path, &mut bytes, answered)?;
        if whole {
            break;
        }
    }
    match is_file(ctx, file, &bytes)? {
        true => Ok(bytes),
        false => Err(corrupt(
            "file",
            file.digest(),
            format!("the bytes answered for {path} are not this file's"),
        )),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
