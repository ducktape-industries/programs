//! files' wire: the ops, queries and replies a view and a client speak, and the tables files keeps.
//! A reader asks `Spans` which blobs hold a file's bytes; `FileObj` is for one that holds its id alone.
#![allow(deprecated)]

pub mod client;
pub mod delivery;
mod examples;
pub mod paths;
pub mod sealed;
pub mod tables;
pub mod tool;

pub use ::program::{AccountNumber, BlobId, Ownership, Party, Principal, code};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use files_trait::{EntryInfo, Node, PUT_FOR, TAKEN_OUT_BY};
use std::collections::BTreeMap;
pub use store::contents::Span;
pub use store::{PageRequest, PageResponse, PageRows};
pub use tables::{PathGuard, guard_key};
pub use text_reads::grep;
pub use text_reads::grep::Fold;

pub const PROGRAM: &str = "ducktape-industries/files";

pub const SEARCH_LANE: &str = "ducktape-industries/files/search";

pub const OWN_FOLDER: &str = "files";

pub fn group_id(chain_id: &[u8], folder: &str) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), PROGRAM.to_owned(), folder.to_owned()))
}

pub use blob::parts::{KIND as CHUNK, Object as FileObj};

pub const CHUNK_SIZE: u64 = blob::parts::SIZE;

pub const FILE: &str = "file";

pub fn chunk_len(size: u64, index: u64) -> u64 {
    let start = index.saturating_mul(CHUNK_SIZE);
    size.saturating_sub(start).min(CHUNK_SIZE)
}

pub fn chunk_lengths(size: u64, chunks: usize) -> Vec<u64> {
    (0..chunks as u64)
        .map(|index| chunk_len(size, index))
        .collect()
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The network's shared disk, where what somebody should have again is kept: documents, data, pictures, an agent's memory, tool files, what a run left. Use it to keep, find, read, change, move or hand over a file, and to say who may write a folder. Everyone on the network reads every file, whoever made or guards it; only a sealed folder hides what it holds, which people make and open on their own devices and no agent can. So a password goes to secrets, code under review to forge, and a text people edit and comment on together to pages. Only the newest contents of a path are kept, beside the record of who changed it, when and why: copy a file before you write over it if the old one may be wanted, and name the snapshot you read it at (base). Guide: ## Lay out a network's shared files, ## Write over a file, ## Say who may write a folder, ## Find something, ## Show a file to somebody with no account, ## Draw on a canvas, ## Links."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make one snapshot of changes, all of them or none: Put, Mkdir, Remove, Move, Symlink. The folders above a path are made where they are not there. In a conversation files_write, files_edit, files_move and files_remove make it. A Put names the file's chunks, blobs of kind chunk put on the network first, 1 MiB each and the last shorter. With base null it writes only where nothing is. To write over, remove or move, base is the snapshot you read (LastChange answers one for a path), and it is refused as stale, naming who changed it, when a path it touches changed since. Each path is written by whom the policy of its nearest guard admits, on it or a folder above it, by any account where there is none, and where a program fills the access role only as its write list there admits you too. What an account puts beneath a program's root is its own alone to write, and the program's that its Put's meta names in source.taken-out-by, if any. Refused whole when a Put brings a new file larger than the network's limit (FileLimit). Returns the new snapshot's id.", returns = BlobId, example = examples::commit)]
    Commit {
        base: Option<BlobId>,
        message: String,
        changes: Vec<Change>,
    } = 1,
    #[tool_op(ends = at_once, description = "Guard a path you own: from then on you alone write it and everything beneath it that keeps no guard of its own, until you let others in with ownership's LetWrite, by the key GuardKey answers. It keeps nobody from reading. Its owner alone guards it (Owner): the account that made it, in a home the account whose home it is, in a program's root that program. It starts on the owner's default policy for files.path, their Only me where they set none. A path guarded already keeps its guard and policy as they are.", example = examples::guard)]
    Guard { path: String } = 5,
    #[tool_op(ends = at_once, description = "Drop a path's guard, so the guard above it decides again, else anyone. Whom the guard's policy admits. A path with no guard of its own is left as it is.", example = examples::unguard)]
    Unguard { path: String },
    #[deprecated(
        note = "a guarded path has its owner on record at ownership as it is made, so nothing is sent in this one's place"
    )]
    #[tool_op(ends = at_once, description = "Refused: it gave guarded paths from before ownership kept owners a record there, and a guarded path has one as it is made.", returns = Option<Vec<u8>>)]
    AdoptOwners {
        kind: String,
        after: Option<Vec<u8>>,
        limit: u64,
    },
    #[tool_op(ends = at_once, description = "Sent by files itself alone: drop the guards a move carried away from their old paths, once ownership moved their records.", example = examples::vacate)]
    Vacate { paths: Vec<String> } = 8,
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Seal an empty folder that keeps a guard of its own, for good: its readers are the people of its read and recover policies (ownership policies: their owner and listed accounts, a group's members; none may let anyone in or name a program), who keep its files' keys in an MLS group. The device whose key signs this frame, a reader's with a live files entry in identity, becomes leaf 0 at epoch 0; the other readers count as seated, so the folder takes no write until a CommitFolder adds their devices. The folder's write policy decides who seals it, as it decides who writes it; audit names who reads the fetch records. No sealed folder may be above or below it.", example = examples::seal_folder)]
    SealFolder {
        path: String,
        read: u64,
        recover: u64,
        audit: u64,
        layout: Layout,
    } = 11,
    #[tool_op(ends = at_once, description = "Sent by a person's device or a company's node, never by an agent. Publish one-time MLS KeyPackages, and optionally a last-resort one that replaces the device's last, for the device whose key signs this frame: a person's key, or a Node-kind device's of any account, holding a live files entry in identity; a Node device joins only company folders. Each is an RFC 9420 KeyPackage of cipher suite 1 whose leaf signature key is that entry's MLS key and whose basic credential is mls_groups::credential(chain id, account). An add takes a one-time one up; it takes the last-resort one only once none is left.", example = examples::publish_key_packages)]
    PublishKeyPackages {
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Move a sealed folder's group to its next epoch: commit is an RFC 9420 PublicMessage commit at the current epoch from the leaf of the device whose key signs this frame, adds and removes by value only; each add a KeyPackage a reader's device published here, used up. After it every leaf is a reader's live device, and every device with KeyPackages of a reader that held no leaf before it is a leaf. welcome is the Welcome for the devices it adds; chain is the key of the epoch it leaves, sealed under the one it opens, which a newcomer reads history by. It clears the folder's Behind.", example = examples::commit_folder)]
    CommitFolder {
        path: String,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        chain: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Ask to be added to a sealed folder's group again, from a device holding a leaf there that cannot follow it: the folder takes no write until a commit removes that leaf and adds the device again.", example = examples::rejoin)]
    Rejoin { path: String } = 15,
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Commit under a sealed folder, as Commit does, from a device holding a leaf of its group at epoch, its current one. Every path is below the folder and each name below it is a 64-hex name id; no symlinks; each Put's meta carries sealed-epoch (epoch) and sealed-wrap (its key wrapped under that epoch's folder key). Refused 'commit first' while the folder is Behind. Returns the new snapshot's id.", returns = BlobId, example = examples::sealed_commit)]
    SealedCommit {
        folder: String,
        epoch: u64,
        base: Option<BlobId>,
        message: String,
        changes: Vec<Change>,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Create, guard and seal your account's own personal folder at a free writable path: the one PersonalOf finds, and ProgramPersonalOf names as program files. Returns its snapshot id. Its signing device establishes the first folder key's verification key and proves possession.", returns = BlobId, example = examples::seal_personal)]
    SealPersonal {
        path: String,
        key: delivery::FolderKey,
    } = 18,
    #[tool_op(ends = later, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. As a device of the account, request the current folder key with a one-use typed receiving key. Replaces the same device's previous pending request. Its end comes once a holder delivers the key, or as the request is replaced or the folder has another key.", example = examples::request_folder_key)]
    RequestFolderKey {
        path: String,
        epoch: u64,
        recipient: delivery::Recipient,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. As a registered holder of the current folder key, deliver sealed replies for a batch of still-current requests. Every recipient counts as a holder immediately.", example = examples::deliver_folder_keys)]
    DeliverFolderKeys {
        path: String,
        epoch: u64,
        answers: Vec<delivery::Grant>,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. As a remaining registered holder, prove possession and replace a personal folder's key, sealing the preceding key for future readers.", example = examples::rotate_folder_key)]
    RotateFolderKey {
        path: String,
        change: delivery::Rotation,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. As a holder of this epoch, publish one ordered batch of sealed Put changes to immediate children of this personal folder. Initial imports skip every name previously written or deleted. Returns the last applied batch sequence for this registration, unchanged on replay.", returns = u64, example = examples::publish_personal)]
    PublishPersonal {
        path: String,
        epoch: u64,
        sequence: u64,
        mode: WriteMode,
        changes: Vec<Change>,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Create, guard and seal your account's personal folder for one program at a free writable path. program is the name that program's views keep their settings under; an account has one folder per program, and program files is its own folder (SealPersonal). Returns its snapshot id. Its signing device establishes the first folder key's verification key and proves possession.", returns = BlobId, example = examples::seal_program_personal)]
    SealProgramPersonal {
        path: String,
        program: String,
        key: delivery::FolderKey,
    },
    #[tool_op(ends = at_once, description = "Set the most bytes a new file holds on this network, or lift the limit with null; a founding sets none. From then on a commit that puts a larger file, sealed or not, is refused whole, naming the file's path, its size and the limit. A larger file already here stays: it reads, moves, and may be put again at its path with the same bytes. The validators' vote or an account holding files' name (programs' Names). FileLimit answers it.", example = examples::set_file_limit)]
    SetFileLimit { bytes: Option<u64> },
    #[tool_op(ends = at_once, description = "Goes on by itself, so nobody has to send it: open the halo lane on which a company folder's node answers a search (`<files>/search`), unless halo lists it already. files sends it as a network founds or adds it, and a node that places files as it loads. Any account, or a node an account claimed.", example = examples::open_lanes)]
    OpenLanes,
    #[tool_op(ends = at_once, description = "Goes on by itself, so nobody has to send it: let go of the bytes of what commits removed or replaced, and have the rows of what is in a folder they moved follow it, a page a call, each booked a block later until none is left. A removal takes its path out of the tree at once, and its bytes leave the network over the blocks after; a folder that moved is whole at its new path at once. One sent by hand does a page more, and starts it again where a booked call was refused. Any account, or a node an account claimed. Returns whether any is left.", returns = bool, example = examples::sweep_removed)]
    SweepRemoved,
    #[tool_op(ends = at_once, description = "Close a sealed folder: it goes with everything under it, its key records and its group, for good. A personal folder is its account's to close, any other whoever may remove its path. key names the seal being closed, so one sealed since stays: a personal folder's current verifier (PersonalFolder), a group folder's group id (Sealed). Nothing sealed under a key is read without it, so when no device holds a personal folder's key any more (FolderHolders), or no device is left in a folder's group, this is how the place is used again: seal another after it. Returns the new snapshot's id.", returns = BlobId, example = examples::close_sealed)]
    CloseSealed { path: String, key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Start another folder in place of a sealed group folder no reader's device opens any more, and keep that one whole: to, a free path, is made, guarded and sealed with the same read, recover and audit policies and layout, and FolderBeside names it from then on. Every file and key record of the folder at path stays where it is, and opens again if a device that holds its key comes back; CloseSealed is what deletes them. key names the seal this is done for, the folder's group id (Sealed). Whom the folder's write policy admits, from a reader's device, which becomes leaf 0 of to's group as SealFolder has it; to belongs to them and starts on their default policy, so set who writes it in the same frame (ownership's LetWrite). Refused while the folder started before it is still sealed, so of two people who ask at once one starts it. Returns the new snapshot's id.", returns = BlobId, example = examples::seal_folder_beside)]
    SealFolderBeside {
        path: String,
        key: Vec<u8>,
        to: String,
    },
    #[tool_op(ends = at_once, description = "Sent by a person's device, through Files or ducktape-sealed, never by an agent. Start another personal folder in place of your account's one at path, and keep that one whole: to, a free path, is created, guarded and sealed as SealProgramPersonal does it, under first, for the same program, so PersonalOf and ProgramPersonalOf answer it from then on, and PersonalBefore answers the one at path. Its files and key records stay where they are: a device that still holds its key opens, writes and hands it over as before; CloseSealed is what deletes it. key names the seal this is done for, the folder's current verifier (PersonalFolder). Refused once another was started in its place, so of two devices that ask at once one starts it. Returns the new snapshot's id.", returns = BlobId, example = examples::seal_personal_beside)]
    SealPersonalBeside {
        path: String,
        key: Vec<u8>,
        to: String,
        first: delivery::FolderKey,
    },
    #[tool_op(
        ends = at_once,
        description = "The next page of what files' rows from earlier builds need. An upgrade starts it and files books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed."
    )]
    CarryOn,
    #[tool_op(
        ends = at_once,
        description = "From a program only: drop the watch it kept from before, which is told until then. Send it once you are subscribed at the subscriptions role, where this files announces each commit. One that still tells watches alone has no such op, so a program that sends it is updated after files."
    )]
    #[deprecated(
        note = "only a program whose watch is kept from before the subscriptions role sends it"
    )]
    DropWatch,
    #[tool_op(
        ends = at_once,
        description = "What a files_* tool that writes sends: its arguments as the tool takes them (a snapshot as its 64 hex digits), run as one act, all of it or none, and answered as the JSON text the tool shows (json). Write puts a file's text or a link, and with write says who may write the path, so the file and its list stand together or neither does. Edit changes part of a text: held is the bytes the file holds now, read with Read, and it is refused as stale where the path holds others by then. SetList says who may write a path, whole (write) or by whom it lets in and takes off (add, remove), and with none of them takes the list away: it guards the path, has ownership keep the list as a policy of the path's owner's, and sets it at the program in the access role where one is. Remove and Move are Commit's. Without a base, what another account made or changed last is not written over, removed or moved: the refusal names the snapshot to read first.",
        returns = tool::ToolSaid,
        example = examples::tool_op
    )]
    Tool(tool::ToolOp),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WriteMode {
    Initial,
    Edit,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PersonalUpdate {
    pub seq: u64,
    pub path: String,
    pub entry: Option<EntryInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PersonalContent {
    pub seq: u64,
    pub path: String,
    pub entry: Option<EntryInfo>,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Layout {
    Company,
    Shared,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedFolder {
    pub read: u64,
    pub recover: u64,
    pub audit: u64,
    pub layout: Layout,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedState {
    pub folder: String,
    pub sealed: SealedFolder,
    pub group: mls_groups::Group,
    pub behind: Option<String>,
}

/// Who opens a sealed folder: the readers of a group, or one account on its own devices.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum SealedTo {
    Group,
    Account(AccountNumber),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Change {
    Put {
        path: String,
        exec: bool,
        meta: BTreeMap<String, String>,
        content: Content,
    },
    Mkdir {
        path: String,
    },
    Remove {
        path: String,
    },
    Move {
        from: String,
        to: String,
    },
    Symlink {
        path: String,
        target: String,
    },
    SetOwnership {
        path: String,
        write: Option<Ownership>,
    },
}

impl Change {
    pub fn paths(&self) -> Vec<&str> {
        match self {
            Change::Put { path, .. }
            | Change::Mkdir { path }
            | Change::Remove { path }
            | Change::Symlink { path, .. }
            | Change::SetOwnership { path, .. } => vec![path],
            Change::Move { from, to } => vec![from, to],
        }
    }

    pub fn says(&self) -> String {
        let name = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
        match self {
            Change::Mkdir { path } => format!("Create {}", name(path)),
            Change::Put { path, .. } => format!("Write {}", name(path)),
            Change::Move { from, to } => format!("Move {from} to {to}"),
            Change::Remove { path } => format!("Delete {}", name(path)),
            Change::Symlink { path, target } => format!("Link {path} to {target}"),
            Change::SetOwnership { path, .. } => format!("Set who can edit {}", name(path)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Content {
    /// `size` bytes in `chunks`, in order: blobs of kind [`CHUNK`] the
    /// network holds, each [`CHUNK_SIZE`] but the last. Their bytes go up
    /// through the node's blob upload, apart from any transaction.
    Chunks { size: u64, chunks: Vec<BlobId> } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum NodeRow {
    File { file: BlobId, size: u64, exec: bool },
    Dir { entries: u64 },
    Symlink { target: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EntryRow {
    pub path: String,
    pub node: NodeRow,
    pub meta: BTreeMap<String, String>,
}

impl From<EntryInfo> for EntryRow {
    fn from(entry: EntryInfo) -> EntryRow {
        EntryRow {
            path: entry.path,
            node: match entry.node {
                Node::File { file, size, exec } => NodeRow::File { file, size, exec },
                Node::Dir { entries, .. } => NodeRow::Dir { entries },
                Node::Symlink { target } => NodeRow::Symlink { target },
            },
            meta: entry.meta,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SnapshotRow {
    pub id: BlobId,
    pub seq: u64,
    pub parent: Option<BlobId>,
    pub root: BlobId,
    pub author: Principal,
    pub height: u64,
    pub time: u64,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Contents {
    pub snapshot: BlobId,
    pub size: u64,
    pub offset: u64,
    pub bytes: Vec<u8>,
    pub eof: bool,
}

/// A file's size and meta, and the spans that hold the range asked, in order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spans {
    pub size: u64,
    pub meta: BTreeMap<String, String>,
    pub spans: Vec<Span>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hit {
    pub path: String,
    pub line: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PatternHit {
    pub path: String,
    pub line: u64,
    pub text: String,
    pub patterns: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Matched {
    pub path: String,
    pub hits: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum DiffKind {
    Added,
    Removed,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DiffEntry {
    pub path: String,
    pub kind: DiffKind,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Head(Option<SnapshotRow>))]
    #[tool_query(description = "The newest snapshot, or null before the first commit. A commit made only inside sealed folders the reader may not read answers with an empty message and author root.", example = examples::head)]
    Head,
    #[ask(Reply::Snapshot(Option<SnapshotRow>))]
    #[tool_query(description = "One snapshot by id, or null. A commit made only inside sealed folders the reader may not read answers with an empty message and author root.", example = examples::snapshot)]
    Snapshot { id: BlobId },
    #[ask(Reply::History(PageResponse<SnapshotRow>))]
    #[tool_query(description = "Every snapshot, newest first, a page at a time, those included that apps make to keep a person's settings: Commits leaves those out, for whoever wants to know what was done here. A commit made only inside sealed folders the reader may not read answers with an empty message and author root.", example = examples::history)]
    History { page: PageRequest },
    #[ask(Reply::Stat { snapshot: Option<BlobId>, entry: Option<EntryInfo> })]
    #[tool_query(description = "What a path reaches through its symlinks (a file with its size and exec bit, or a directory) at its real path, and its meta; a symlink that reaches nothing answers itself; null where nothing is. at null reads the head.", example = examples::stat)]
    Stat { path: String, at: Option<BlobId> },
    #[ask(Reply::Listing { snapshot: Option<BlobId>, entries: PageResponse<EntryInfo> })]
    #[tool_query(description = "A directory's entries, a page at a time: the directory a path reaches through its symlinks, each entry at its real path, a symlink in it listed as itself.", example = examples::list)]
    List {
        path: String,
        at: Option<BlobId>,
        page: PageRequest,
    },
    #[ask(Reply::Contents(crate::Contents))]
    #[tool_query(description = "len bytes of a file from offset, with the file's size and whether the read reached its end (eof). The path is read through its symlinks. An op reads it through $reads: asked from a block it is refused once the network keeps contents in storages.", example = examples::read)]
    Read {
        path: String,
        at: Option<BlobId>,
        offset: u64,
        len: u64,
    },
    #[ask(Reply::Listing { snapshot: Option<BlobId>, entries: PageResponse<EntryInfo> })]
    #[tool_query(description = "Every file and directory whose path starts with prefix, in path order. A prefix whose folders run through a symlink is read where they lead, its last part kept as written (a trailing / follows a link it names); a symlink the walk meets is listed, not followed.", example = examples::find)]
    Find {
        prefix: String,
        at: Option<BlobId>,
        page: PageRequest,
    },
    #[ask(Reply::Hits { snapshot: Option<BlobId>, hits: PageResponse<Hit> })]
    #[tool_query(description = "Each line under prefix that holds pattern, as written: GrepAny with one pattern, and paged as it is, so a rare pattern over a large tree answers pages with few hits or none, each with next.", example = examples::grep)]
    Grep {
        pattern: String,
        prefix: String,
        at: Option<BlobId>,
        page: PageRequest,
    },
    #[ask(Reply::Diff(Vec<DiffEntry>))]
    #[tool_query(description = "The paths under prefix that were added, removed or modified between two snapshots, folded from what each commit recorded: a removed or moved folder is one entry. It answers whole, and reads every commit between the two: Changes answers snapshots far apart a page at a time.", example = examples::diff)]
    Diff {
        from: BlobId,
        to: BlobId,
        prefix: String,
    },
    #[ask(Reply::Guarded(Option<String>))]
    #[tool_query(description = "The nearest guarded path at or above path, whose policy in the ownership program decides who writes it, or null where anyone does. GuardKey answers the key that policy is asked and changed by.", example = examples::guarded)]
    Guarded { path: String } = 11,
    #[ask(Reply::Owner(Option<Party>))]
    #[tool_query(description = "Who owns path by files' rule, and so alone may guard it: the account that made it, for a home folder the account it is recorded to, for a program's root that program; null where nothing owns it. Handing a guarded path on does not change this: whose the guard is by then, and so who says who writes there, ownership's Record answers, by the key GuardKey gives.", example = examples::owner)]
    Owner { path: String },
    #[ask(Reply::Found { snapshot: Option<BlobId>, hits: PageResponse<PatternHit> })]
    #[tool_query(description = "Each line holding any of patterns as literal text, under prefix, with its path, its line number and patterns: the indices of the patterns it holds. fold exact matches as written; ascii also matches ASCII letters in the other case (A-Z as a-z), and every other character only as written. A pattern holding newlines matches across lines (CRLF counts as one newline): its hit is the line it starts on, with every line it spans, and patterns spanning different numbers of lines that match at one line give a hit each. Hits come in path and line order. A page ends at its limit of hits (past it only by more hits at the line that reached it) or once it has read files' chunk size (1 MiB) of file bytes, or sooner where it opened many files and folders for them, and next goes on from there, inside a file if need be.", example = examples::grep_any)]
    GrepAny {
        patterns: Vec<String>,
        fold: Fold,
        prefix: String,
        at: Option<BlobId>,
        page: PageRequest,
    },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Plain-text labels from current file metadata for decoded path components, sorted and deduplicated, a page at a time. Missing entries have a null label. An omitted limit returns one reference; resume the same paths with next.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Matched { snapshot: Option<BlobId>, files: PageResponse<Matched> })]
    #[tool_query(description = "Each file under prefix holding any of patterns, matched and paged as GrepAny does, once and in path order: without count hits is null and a file is read no further than its first hit; with count hits is how many it holds. A page ends at its limit of files, and a file a page ends inside is counted on each page that reads part of it.", example = examples::grep_files)]
    GrepFiles {
        patterns: Vec<String>,
        fold: Fold,
        prefix: String,
        at: Option<BlobId>,
        count: bool,
        page: PageRequest,
    },
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[tool_query(description = "A preview of the link to path (its decoded components) at the head: an .html or .htm file as a page, another text file as its first lines (at most lines of them, each cut at 512 characters with …, read from its first chunk), a folder as its entry count; null where nothing is.", example = examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::Sealed(Option<SealedState>))]
    #[tool_query(description = "The sealed folder at or above path: its path, its read, recover and audit policies, layout and the policies' revision it last committed at, its MLS group (group id, epoch, leaves, Behind, accounts seated since its last commit), and why it is Behind now, or null when it takes writes; null where no folder is sealed.", example = examples::sealed)]
    Sealed { path: String },
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "A sealed folder's commits from epoch from on, each with the epoch it was made at, at most limit of them: what a member applies, in order, to reach the folder's epoch.", example = examples::folder_commits)]
    FolderCommits { path: String, from: u64, limit: u32 },
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The Welcome the folder's commit made at epoch carried, or null.", example = examples::folder_welcome)]
    FolderWelcome { path: String, epoch: u64 },
    #[ask(Reply::KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>))]
    #[tool_query(description = "One KeyPackage an add may take for each of devices, in the order asked: one under the device's current files MLS key, a one-time one while any is left, else the last-resort one, else null.", example = examples::key_packages)]
    KeyPackages { devices: Vec<Vec<u8>> },
    #[ask(Reply::Chain(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "A sealed folder's key chain from epoch from on, at most limit links: each the key of the epoch before, sealed under that epoch's key, so a device that joined late opens what was written before it.", example = examples::chain)]
    Chain { path: String, from: u64, limit: u32 } = 22,
    #[ask(Reply::Readers(Vec<u64>))]
    #[tool_query(description = "The readers of the sealed folder at or above path, in account order past after, at most limit of them: the people of its read and recover policies now, whose devices with a live files entry a commit makes its leaves.", example = examples::readers)]
    Readers {
        path: String,
        after: Option<u64>,
        limit: u32,
    },
    #[ask(Reply::Listing { snapshot: Option<BlobId>, entries: PageResponse<EntryInfo> })]
    #[tool_query(description = "Every head file whose name ends in a dot and extension (the text after its last dot, never a name's first character), newest created first a page at a time, read from an index every commit keeps rather than a walk of the tree. A file is created by the commit that first put it at its path; rewriting or moving it keeps that, and files created before files recorded its commits come last, in the order of the paths they were first put at. Paths in a sealed folder the reader may not read are left out, so a page may hold fewer than its limit and still go on. An extension that is empty or holds a dot or a slash is refused, and so is every one until the walk an upgrade starts (CarryOn goes on with it) has put the files that predate the index in it.", example = examples::find_by_extension)]
    FindByExtension {
        extension: String,
        page: PageRequest,
    } = 25,
    #[ask(Reply::PersonalFolder(Option<delivery::State>))]
    #[tool_query(description = "The personal folder enclosing path, its account, current key epoch and whether an account departure requires rotation. No folder key is returned.", example = examples::personal_folder)]
    PersonalFolder { path: String },
    #[ask(Reply::PersonalFolder(Option<delivery::State>))]
    #[tool_query(description = "The account's own personal folder, the one SealPersonal makes and ProgramPersonalOf names as program files, null only before it is established. No key is returned.", example = examples::personal_of)]
    PersonalOf { account: AccountNumber },
    #[ask(Reply::FolderRequest(Option<delivery::Request>))]
    #[tool_query(description = "One device's outstanding folder key request at this epoch. A departure invalidates delivery for that entire epoch.", example = examples::folder_request)]
    FolderRequest {
        path: String,
        epoch: u64,
        signer: Vec<u8>,
    },
    #[ask(Reply::FolderRequests(PageResponse<delivery::Request>))]
    #[tool_query(description = "A page of pending folder key requests in device key order. Only the current epoch is available, and not after an account departure.", example = examples::folder_requests)]
    FolderRequests {
        path: String,
        epoch: u64,
        page: PageRequest,
    },
    #[ask(Reply::FolderGrant(Option<delivery::Grant>))]
    #[tool_query(description = "The sealed folder key delivery for one signing key at one epoch. Only the requested receiving key opens it.", example = examples::folder_grant)]
    FolderGrant {
        path: String,
        epoch: u64,
        signer: Vec<u8>,
    },
    #[ask(Reply::PersonalUpdates(PageResponse<PersonalUpdate>))]
    #[tool_query(description = "For this folder's account, the immediate children last changed after since, in snapshot and path order. Each row carries its current entry or a deletion. Finish the page stream before advancing past a snapshot.", example = examples::personal_updates)]
    PersonalUpdates {
        path: String,
        since: u64,
        page: PageRequest,
    },
    #[ask(Reply::PersonalApplied(u64))]
    #[tool_query(description = "The last batch sequence accepted for this personal folder and device registration, zero before its first batch.", example = examples::personal_applied)]
    PersonalApplied {
        path: String,
        device: delivery::Admission,
    },
    #[ask(Reply::PersonalFolder(Option<delivery::State>))]
    #[tool_query(description = "The personal folder this account keeps for program, null only before it is established; program files is the account's own folder (PersonalOf). No key is returned.", example = examples::program_personal_of)]
    ProgramPersonalOf {
        account: AccountNumber,
        program: String,
    },
    #[ask(Reply::ChangedSince(Option<SnapshotRow>))]
    #[tool_query(description = "The newest commit after snapshot that changed path, something below it or a folder above it, or null while none did: whether what you read at a snapshot still stands, without reading it again. It is judged as a commit's base is, so a put of the same bytes counts, and path is taken as written, with no symlink followed. A snapshot older than the changes files records is refused as stale; a path in a sealed folder the reader may not read answers null.", example = examples::changed_since)]
    ChangedSince { path: String, snapshot: BlobId },
    #[ask(Reply::FileLimit(Option<u64>))]
    #[tool_query(description = "The most bytes a new file holds on this network, which SetFileLimit sets; null while none is set.", example = examples::file_limit)]
    FileLimit,
    #[ask(Reply::Entries(Vec<Option<EntryRow>>))]
    #[tool_query(description = "What stands at each of paths at the head, in the order asked, each read as Stat reads it: null where nothing is. It names no snapshot, and a directory only by how many entries it holds, so the answer changes only when what stands at one of the paths does.", example = examples::entries)]
    Entries { paths: Vec<String> },
    #[ask(Reply::Spans(Option<Spans>))]
    #[tool_query(description = "Which blobs hold len bytes of a file from offset, by the file object an entry names: its size and meta, and each span (a blob, where in it the bytes start and how many) in order, cut at the file's end. null where the network holds no such file. Ask this rather than decode the object and count its chunks.", example = examples::spans)]
    Spans { file: BlobId, offset: u64, len: u64 },
    #[ask(Reply::Rows(PageRows<EntryRow>))]
    #[tool_query(description = "The entries of a directory at the head, a page at a time, read as List reads them. It names no snapshot, and a directory in it only by how many entries it holds, so the answer changes only when what stands right in the directory does: the query to keep standing while a folder is open. A page goes on by name, whatever was committed since the page before it.", example = examples::folder)]
    Folder { path: String, page: PageRequest },
    #[ask(Reply::Rows(PageRows<EntryRow>))]
    #[tool_query(description = "Every head file whose name ends in a dot and extension, newest created first a page at a time, as FindByExtension finds them, refused while that is. It names no snapshot, so the answer changes only when one of those files does.", example = examples::with_extension)]
    WithExtension {
        extension: String,
        page: PageRequest,
    },
    #[ask(Reply::LastChange(Option<SnapshotRow>))]
    #[tool_query(description = "The commit since which what stands at path stands as it does: the newest that changed path, something below it or a folder above it, or, when none did since files began to record changes, the oldest commit it can vouch for. Its id is a base a commit to path may name, and the answer changes only when path does. null before the first commit and for a path in a sealed folder the reader may not read; path is taken as written, with no symlink followed.", example = examples::last_change)]
    LastChange { path: String },
    #[ask(Reply::Homes(Vec<Option<String>>))]
    #[tool_query(description = "The home folder of each of accounts, in the order asked: the one recorded as its own, which stays its own whatever the account is named later, or the one it gets with its first write there; null for no such account. Ask this for the path, never build it from a name.", example = examples::homes)]
    Homes { accounts: Vec<u64> },
    #[ask(Reply::FolderHolders(PageRows<Open<delivery::Holder>>))]
    #[tool_query(description = "Each device registration that was given the key of this personal folder's current epoch, and whether it still acts for the account: the one that established the epoch leads the first page, beside its rows, then those it was delivered to. A device that has since changed its signing key finds its earlier registration here, and with it the key it kept under it, which it proves by replacing the key (RotateFolderKey). Where no other registration acts and this device kept no key, no one is left to answer a request for it: close the folder (CloseSealed) and seal another.", example = examples::folder_holders)]
    FolderHolders { path: String, page: PageRequest },
    #[ask(Reply::FolderStart(u64))]
    #[tool_query(description = "Which start of its group a folder at path is on, or would be sealed as: 0 until one sealed there is closed, then one more each time. The group's id names it, so the device that seals reads it first.", example = examples::folder_start)]
    FolderStart { path: String },
    #[ask(Reply::FolderBeside(Option<String>))]
    #[tool_query(description = "The folder started in place of the sealed group folder at path (SealFolderBeside), while it is still sealed as it was started; null where none was, or it is closed. A personal folder's is what PersonalOf or ProgramPersonalOf answers.", example = examples::folder_beside)]
    FolderBeside { path: String },
    #[ask(Reply::PersonalFolders(PageRows<Open<delivery::State>>))]
    #[tool_query(description = "The personal folders this account kept for program before the one it keeps now, each set aside whole when another was started in its place (SealPersonalBeside), in path order: each one's key epoch and whether a departure requires rotation, as PersonalFolder answers it. No key is returned.", example = examples::personal_before)]
    PersonalBefore {
        account: AccountNumber,
        program: String,
        page: PageRequest,
    },
    #[ask(Reply::PersonalContents(PageRows<Open<PersonalContent>>))]
    #[tool_query(description = "The rows of PersonalUpdates with what each file holds, so a device takes a folder in by the page rather than by the file: for this folder's account, the immediate children last changed after since, in snapshot and path order, each with its current entry or a deletion and the first bytes of its file, up to one chunk (1 MiB). A page ends at its limit, or before the row whose bytes would take it past one chunk in all. Read the rest of a longer file with Read. Finish the page stream before advancing past a snapshot.", example = examples::personal_contents)]
    PersonalContents {
        path: String,
        since: u64,
        page: PageRequest,
    },
    #[ask(Reply::Changes(PageRows<DiffEntry>))]
    #[tool_query(description = "What Diff answers, however many commits lie between: a page folds the changes of page.limit commits, in the order that leads from one snapshot to the other, so whoever applies the pages in turn ends at the other. A page whose commits changed nothing under prefix is empty and still goes on. A snapshot older than the changes files records is refused as stale.", example = examples::changes)]
    Changes {
        from: BlobId,
        to: BlobId,
        prefix: String,
        page: PageRequest,
    },
    #[ask(Reply::LastChanges(Vec<Option<BlobId>>))]
    #[tool_query(description = "The id of the commit LastChange names for each of paths, in the order asked: whoever keeps a folder's entries reads again only the folders whose id moved. null where LastChange answers null.", example = examples::last_changes)]
    LastChanges { paths: Vec<String> },
    #[ask(Reply::Rows(PageRows<EntryRow>))]
    #[tool_query(description = "The entries of a directory at the head as a person reads them: its folders first, then the rest, each by name, a page at a time. Else it is Folder: the answer changes only when what stands right in the directory does, and a page goes on by name, whatever was committed since the page before it.", example = examples::listing)]
    Listing { path: String, page: PageRequest },
    #[ask(Reply::GuardKey(Option<GuardKey>))]
    #[tool_query(description = "Who may write path starts here: the guarded path that decides it, itself or the nearest above, and that path's key in the ownership program. Ownership's Rule, of that item of this program's, answers the policy: its owner, who always may write, and whom else it lets. Relink, with the same key, puts the path under another policy of its owner's. null where nothing guards path, so anyone writes it, and for a path in a sealed folder the reader may not read.", example = examples::guard_key)]
    GuardKey { path: String },
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: a path outside a sealed personal folder always Comes, at the next commit that names it or a path below it. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::Paths(PageRows<String>))]
    #[tool_query(description = "The paths beneath path that keep a guard of their own, in path order, a page at a time: each one's own policy decides who writes it, so whoever is let in or taken off at path is neither there (GuardKey asked of one names it and its key). One in a sealed folder the reader may not read is left out, so a page may hold few and still go on.", example = examples::guarded_beneath)]
    GuardedBeneath { path: String, page: PageRequest },
    #[ask(Reply::SealedTo(Vec<Option<Open<SealedTo>>>))]
    #[tool_query(description = "To whom the folder sealed right at each of paths is sealed, in the order asked: a group, whose seal Sealed answers, or one account's own devices, whose folder PersonalFolder answers. null where no folder is sealed at that very path, one below a sealed folder too. It says of a listing's rows which of them are sealed, and which of Sealed and PersonalFolder to ask of a path. Below a sealed folder names are not sent in the clear, so whoever looks for the seal over a path asks each folder over it from the top down, one at a time.", example = examples::sealed_to)]
    SealedTo { paths: Vec<String> },
    #[ask(Reply::Rows(PageRows<EntryRow>))]
    #[tool_query(description = "The files, folders and links at the head whose own name holds text, for whoever knows part of a name and not where it is: every word of text, split at spaces, has to be somewhere in the name, in either case, and .png finds the pictures of that kind. Read from an index every commit keeps rather than a walk of the tree. under is the folder to look in, however deep, / for everywhere. Names with a word that starts as text does come before those that hold it further in, and among each the ones nearest the top first, those equally near newest created first, or in the order of their paths where under names a folder. A long id or hash is found by how it begins. What lies below a sealed folder is never found here: its names are not in the open. A page may hold fewer than its limit, or none, and still go on. It names no snapshot, so the answer changes only when a name it covers does. What is in a folder that was moved is found at its new path from that block on; for some blocks it keeps the place in the order its old depth gave it, a search under a folder answers in the order of one everywhere, and one under a folder that began before the move is refused when it goes on: search again. Refused until the walk an upgrade starts (CarryOn goes on with it) has put the names that predate the index in it.", example = examples::find_by_name)]
    FindByName {
        text: String,
        under: String,
        page: PageRequest,
    },
    #[ask(Reply::LinkContents(Option<::store::contents::LinkedContents>))]
    #[tool_query(description = "Which blobs hold len bytes, from offset, of the file at a link path of files: what any program whose links name bytes answers, so a reader of a link needs no other query of files. version is another once the file's contents change, size is how many bytes it has in all, and each span names a blob, where in it the bytes start and how many. A symlink is followed. null where no file stands.", example = examples::link_contents)]
    LinkContents(::store::contents::LinkContents),
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "The files, folders and links that text finds, for whoever looks for something without saying which program keeps it: each whose own name holds every word of it, by any part, as its link, its name and the folder it is in, in FindByName's order. FindByName answers the entries themselves, and looks in one folder alone. A page may hold fewer than its limit, or none, and still have next. Refused until the walk an upgrade starts has put the names that predate the index in it.", example = examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::History(PageResponse<SnapshotRow>))]
    #[tool_query(description = "The commits to read as what people and agents did here, newest first, a page at a time: without those that make, write or close a personal folder, where an account's own apps keep its settings, and those made only inside sealed folders the reader may not read. A page may hold fewer than its limit, or none, and still go on. After the upgrade that brings this query, a commit made before it is answered once the walk that upgrade starts (CarryOn goes on with it) has reached it.", example = examples::commits)]
    Commits { page: PageRequest },
    #[ask(Reply::LinkThings(::store::things::Things))]
    #[tool_query(description = "What stands at each link into files, as a line of a list keeps it for whoever asks, a page at a time: a file or folder by its own name, a web page by its title, the asker's home and /shared by what files calls them. Where nothing stands any more it leaves lists. What is under a sealed folder answers by the last step of its path alone, whether or not anything stands there. A page whose contents this node cannot read is called by its file's name.", example = examples::link_things)]
    LinkThings(::store::things::LinkThings),
    #[ask(Reply::LinksListed(::store::things::Listed))]
    #[tool_query(description = "The folders files starts from for whoever asks: their home, for an asker with an account, then /shared.", example = examples::links_listed)]
    LinksListed(::store::things::LinksListed),
    #[ask(Reply::LinksInside(::store::found::Inside))]
    #[tool_query(description = "The files whose text holds each of several texts, for whoever looks for something without saying which program keeps it: each file with a line that has every word of the text, as its link, that line from the word found on, and its path. It reads every text file there is, so where they hold more than about 1 MiB together it reads none, and says so in unread, which also names each file too long to be read here. grep and grep_any read any number of them, a part at a time. No block reads what files hold: it is asked off the block path.", example = examples::links_inside)]
    LinksInside(::store::found::LinksInside),
    #[ask(Reply::Tool { json: String, found_nothing: bool })]
    #[tool_query(description = "What a files_* tool that reads asks: its arguments as the tool takes them (a snapshot as its 64 hex digits, a page's next as cursor), answered as the JSON text the tool shows (json), and whether a search found nothing at all (found_nothing). Read, Grep and Diff read what files hold: an op asks them through $reads.", example = examples::tool)]
    Tool(tool::ToolQuery),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct GuardKey {
    pub guarded: String,
    pub key: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Head(Option<SnapshotRow>),
    Snapshot(Option<SnapshotRow>),
    History(PageResponse<SnapshotRow>),
    Stat {
        snapshot: Option<BlobId>,
        entry: Option<EntryInfo>,
    },
    Listing {
        snapshot: Option<BlobId>,
        entries: PageResponse<EntryInfo>,
    },
    Contents(Contents),
    Hits {
        snapshot: Option<BlobId>,
        hits: PageResponse<Hit>,
    },
    Diff(Vec<DiffEntry>),
    Guarded(Option<String>) = 10,
    Owner(Option<Party>),
    Found {
        snapshot: Option<BlobId>,
        hits: PageResponse<PatternHit>,
    },
    LinkPreviews(::store::labels::Labels),
    Matched {
        snapshot: Option<BlobId>,
        files: PageResponse<Matched>,
    },
    LinkPreview(Option<::program::preview::Preview>),
    Sealed(Option<SealedState>),
    Commits(Vec<(u64, Vec<u8>)>),
    Welcome(Option<Vec<u8>>),
    KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>),
    Chain(Vec<(u64, Vec<u8>)>) = 21,
    Readers(Vec<u64>),
    PersonalFolder(Option<delivery::State>) = 24,
    FolderRequests(PageResponse<delivery::Request>),
    FolderGrant(Option<delivery::Grant>),
    PersonalUpdates(PageResponse<PersonalUpdate>),
    PersonalApplied(u64),
    FolderRequest(Option<delivery::Request>),
    ChangedSince(Option<SnapshotRow>),
    FileLimit(Option<u64>),
    Entries(Vec<Option<EntryRow>>),
    Spans(Option<Spans>),
    Rows(PageRows<EntryRow>),
    LastChange(Option<SnapshotRow>),
    Homes(Vec<Option<String>>),
    FolderHolders(PageRows<Open<delivery::Holder>>),
    FolderStart(u64),
    FolderBeside(Option<String>),
    PersonalFolders(PageRows<Open<delivery::State>>),
    PersonalContents(PageRows<Open<PersonalContent>>),
    Changes(PageRows<DiffEntry>),
    LastChanges(Vec<Option<BlobId>>),
    GuardKey(Option<GuardKey>),
    LinkEnds(::store::ends::Endings),
    Paths(PageRows<String>),
    SealedTo(Vec<Option<Open<SealedTo>>>),
    LinkContents(Option<::store::contents::LinkedContents>),
    LinksFound(::store::found::Found),
    LinkThings(::store::things::Things),
    LinksListed(::store::things::Listed),
    LinksInside(::store::found::Inside),
    Tool {
        json: String,
        found_nothing: bool,
    },
}

/// files as its callers speak to it.
pub struct Contract;

impl Query {
    /// Whether the answer holds what files hold, which no block reads: an op asks it through
    /// `$reads`.
    pub fn reads_contents(&self) -> bool {
        match self {
            Query::Read { .. }
            | Query::Grep { .. }
            | Query::GrepAny { .. }
            | Query::GrepFiles { .. }
            | Query::LinkPreview { .. }
            | Query::PersonalContents { .. }
            | Query::LinkThings(_)
            | Query::LinksInside(_) => true,
            Query::Tool(tool) => tool.reads_contents(),
            _ => false,
        }
    }
}

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Commit",
            "-",
            "-",
            "-",
            "Guard",
            "Unguard",
            "AdoptOwners",
            "Vacate",
            "-",
            "-",
            "SealFolder",
            "PublishKeyPackages",
            "CommitFolder",
            "-",
            "Rejoin",
            "SealedCommit",
            "-",
            "SealPersonal",
            "RequestFolderKey",
            "DeliverFolderKeys",
            "RotateFolderKey",
            "PublishPersonal",
            "SealProgramPersonal",
            "SetFileLimit",
            "OpenLanes",
            "SweepRemoved",
            "CloseSealed",
            "SealFolderBeside",
            "SealPersonalBeside",
            "CarryOn",
            "DropWatch",
            "Tool",
        ]
    );
}
