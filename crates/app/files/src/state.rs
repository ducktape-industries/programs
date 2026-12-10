//! Everything files keeps in its own state: the head, every snapshot it minted in commit order,
//! what each commit changed, named pins (files.pin) and guarded paths (files.path). Trees and
//! bytes live in blobs.
use ::program::{BlobId, Error, ProgramId, QueryCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Kind, Map, Owned};

use crate::objects::digest;
use crate::paths::join;
use crate::{DiffEntry, LostFile, Node, PinRow, SnapshotRow};

pub const HEAD: Item<SnapshotRow> = Item::new("head");
pub const HISTORY: Map<u64, SnapshotRow> = Map::new("history/");
pub const SNAPSHOTS: Map<[u8; 32], u64> = Map::new("snapshot/");
pub const PINS: Map<String, Owned<PinRow>> = Map::new("pin/");
pub const GUARDED: Map<String, Owned<PathGuard>> = Map::new("guarded/");
pub const COUNT: Item<u64> = Item::new("count");
pub const CHANGED: Map<String, u64> = Map::new("changed/");
pub const TOUCHED: Map<String, u64> = Map::new("touched/");
pub const DIFFS: Map<u64, Vec<DiffEntry>> = Map::new("diff/");
pub const RECORDED_FROM: Item<u64> = Item::new("recorded_from");
// each program told of every commit, and the prefix it hears them under
pub const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("watchers/");
// each sealed folder (sealed.rs), and the key of each epoch before sealed under the next one's
pub const SEALED: Map<String, crate::SealedFolder> = Map::new("sealed/");
pub const CHAIN: Map<(String, u64), Vec<u8>> = Map::new("sealed-chain/");
pub const LOST: Map<String, LostFile> = Map::new("lost/");
pub const EXTENSION_OF: Map<String, Indexed> = Map::new("extension-of/");
pub const BY_EXTENSION: Map<(String, u64, String), Node> = Map::new("by-extension/");
pub const EXTENSION_WALK: Item<ExtensionWalk> = Item::new("extension-walk");
pub use mls_groups::{COMMITS, GROUPS, KEY_PACKAGES, WELCOMES};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PathGuard {
    pub rev: u64,
}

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

impl Kind for PathGuard {
    const KIND: &'static str = "files.path";
}

impl Kind for PinRow {
    const KIND: &'static str = "files.pin";
}

pub fn guard_key(path: &str) -> Vec<u8> {
    GUARDED.key(&path.to_owned())
}

pub(crate) fn newest_first(seq: u64) -> u64 {
    u64::MAX - seq
}

pub(crate) fn minted(ctx: &QueryCtx, id: &BlobId) -> Result<SnapshotRow, Error> {
    let unknown = || {
        not_found(format!(
            "files minted no snapshot {}",
            abi::hex(id.digest())
        ))
    };
    let seq = SNAPSHOTS.get(ctx, &digest(id)?)?.ok_or_else(unknown)?;
    HISTORY.get(ctx, &newest_first(seq))?.ok_or_else(unknown)
}

pub(crate) fn resolve(ctx: &QueryCtx, at: Option<&BlobId>) -> Result<Option<SnapshotRow>, Error> {
    match at {
        Some(id) => minted(ctx, id).map(Some),
        None => HEAD.get(ctx),
    }
}

pub(crate) fn recorded_since(ctx: &QueryCtx, base: u64) -> Result<bool, Error> {
    Ok(RECORDED_FROM
        .get(ctx)?
        .is_some_and(|first| base + 1 >= first))
}

pub(crate) fn changed_after(
    ctx: &QueryCtx,
    segments: &[String],
    base: u64,
) -> Result<Option<(u64, usize)>, Error> {
    let after = |seq: Option<u64>| seq.filter(|seq| *seq > base);
    let mut newest = after(CHANGED.get(ctx, &join(segments))?).map(|seq| (seq, segments.len()));
    for len in 1..segments.len() {
        let folder = after(TOUCHED.get(ctx, &join(&segments[..len]))?).map(|seq| (seq, len));
        newest = newest.max(folder);
    }
    Ok(newest)
}
