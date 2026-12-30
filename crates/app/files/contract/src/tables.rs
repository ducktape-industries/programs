//! Every table files keeps, with the rows it holds: what a view follows and reads.
use ::program::{AccountNumber, BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Kind, Map, Owned, Set};

use crate::{DiffEntry, Node, SnapshotRow};

pub const HEAD: Item<SnapshotRow> = Item::new("head");
pub const HISTORY: Map<u64, SnapshotRow> = Map::new("history/");
// the commits of HISTORY, by its keys, that make, write or close no personal folder
pub const COMMITS: Set<u64> = Set::new("commits/");
pub const SNAPSHOTS: Map<[u8; 32], u64> = Map::new("snapshot/");
pub const GUARDED: Map<String, Owned<PathGuard>> = Map::new("guarded/");
pub const COUNT: Item<u64> = Item::new("count");
pub const FILE_LIMIT: Item<u64> = Item::new("file-limit");
pub const CHANGED: Map<String, u64> = Map::new("changed/");
pub const TOUCHED: Map<String, u64> = Map::new("touched/");
pub const DIFFS: Map<u64, Vec<DiffEntry>> = Map::new("diff/");
// what stands at each path of the head, and the tree of each folder there
pub const STANDS: Map<String, Stands> = Map::new("stands/");
pub const FOLDERS: Map<String, FolderNow> = Map::new("folder/");
pub const STANDS_WHOLE: Item<bool> = Item::new("stands-whole");
pub const RECORDED_FROM: Item<u64> = Item::new("recorded_from");
pub const HOMES: Map<String, u64> = Map::new("home/");
pub const HOME_OF: Map<u64, String> = Map::new("home-of/");
pub const HOMES_RECORDED: Item<u64> = Item::new("homes-recorded");
pub const LEAVING: Map<Vec<u8>, Leaving> = Map::new("leaving/");
pub const LINED_AGAIN: Map<Vec<u8>, u32> = Map::new("lined-again/");
pub const SWEEPING: Item<Sweeping> = Item::new("sweeping");
// each program whose watch is kept from before subscriptions, and the prefix it hears commits under
pub const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("watchers/");
// each program told of every commit, and the prefix it hears them under
// each sealed folder (sealed.rs), and the key of each epoch before sealed under the next one's
pub const SEALED: Map<String, crate::SealedFolder> = Map::new("sealed/");
pub const BESIDE: Map<String, (String, Vec<u8>)> = Map::new("sealed-beside/");
pub const FOLDER_UPDATES: Map<(String, u64, String), ()> = Map::new("personal-updates/");
pub const APPLIED: Map<(String, Vec<u8>, u64), u64> = Map::new("personal-applied/");
pub const PERSONAL_OF: Map<u64, String> = Map::new("personal-of/");
pub const PROGRAM_PERSONAL_OF: Map<(u64, String), String> = Map::new("program-personal-of/");
pub const PERSONAL_BEFORE: Map<(u64, String, String), ()> = Map::new("personal-before/");
pub const PERSONAL: Map<String, crate::delivery::Personal> = Map::new("personal/");
pub const ESTABLISHED: Map<String, (crate::delivery::Admission, u64)> =
    Map::new("personal-established/");
pub const REQUESTS: Map<(String, u64, Vec<u8>), crate::delivery::Request> =
    Map::new("personal-request/");
pub const GRANTS: Map<(String, u64, Vec<u8>), crate::delivery::Grant> = Map::new("personal-grant/");
pub const CHAIN: Map<(String, u64), Vec<u8>> = Map::new("sealed-chain/");
pub const EXTENSION_OF: Map<String, Indexed> = Map::new("extension-of/");
pub const BY_EXTENSION: Map<(String, u64, String), Node> = Map::new("by-extension/");
pub const EXTENSION_WALK: Item<ExtensionWalk> = Item::new("extension-walk");
pub const DATED_TO: Item<DatedTo> = Item::new("dated-to");
pub const NAMED: Set<(String, u32, u64, String)> = Set::new("named/");
pub const NAMED_BY_PATH: Set<(String, u32, String)> = Set::new("named-by-path/");
pub const NAMED_BY_PATH_WHOLE: Item<bool> = Item::new("named-by-path-whole");
pub const WITHIN_A_WORD: Set<(String, String)> = Set::new("within-a-word/");
pub const NAMES_WALK: Item<NamesWalk> = Item::new("names-walk");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PathGuard {
    pub rev: u64,
}

/// What a path is and which account made it, since the commit that last named it or moved it with a
/// folder above it. Where a folder above it was named later, nothing stands at it any more.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stands {
    pub since: u64,
    pub is: Standing,
    pub creator: Option<AccountNumber>,
}

/// A path as it is itself, so a folder whatever it holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    File { file: BlobId, size: u64, exec: bool },
    Folder,
    Symlink { target: String },
}

impl From<Node> for Standing {
    fn from(node: Node) -> Standing {
        match node {
            Node::File { file, size, exec } => Standing::File { file, size, exec },
            Node::Dir { .. } => Standing::Folder,
            Node::Symlink { target } => Standing::Symlink { target },
        }
    }
}

/// What a folder holds now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FolderNow {
    pub tree: BlobId,
    pub entries: u64,
}

/// What an entry's name ends in, empty for what is no file or ends in nothing, and the commit that
/// made the entry.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Indexed {
    pub extension: String,
    pub created: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ExtensionWalk {
    Tree { next: Vec<String>, until: u64 },
    History { next: u64, until: u64 },
    Done,
}

/// How far the walk over the names of older entries came: past the entry at a path, or to the end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum NamesWalk {
    Past(Vec<String>),
    Done,
}

/// The commit whose files the walk's last run dated in part: the entry of its diff it reached, and
/// the file it dated last beneath that entry's path.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DatedTo {
    pub commit: u64,
    pub entry: u64,
    pub after: Option<String>,
}

/// The block `SweepRemoved` is booked at, and the newest commit a build that books it has seen.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sweeping {
    pub at: u64,
    pub seen: u64,
}

/// What a commit took from a path, still on lines there, and where letting them go is at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Leaving {
    pub path: String,
    pub node: Node,
    pub next: Place,
}

/// A chunk of the file at the names beneath a node, by its place in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub beneath: Vec<String>,
    pub chunk: u64,
}

impl Kind for PathGuard {
    const KIND: &'static str = "files.path";
}

pub fn guard_key(path: &str) -> Vec<u8> {
    GUARDED.key(&path.to_owned())
}

pub const OWNED: [&str; 1] = [<PathGuard as Kind>::KIND];
