//! A snapshot as a person writes it, and how large a file's patch is worked out.
use ::program::{BlobId, Error};
use files_trait::Snapshot;

pub const PATCH_SIDE_BYTES: u64 = 262_144;

pub const PATCH_COST: u64 = 1024;

pub fn named_snapshot(text: &str) -> Result<BlobId, Error> {
    text.parse().map(Snapshot::id)
}

pub fn snapshot(text: &Option<String>) -> Result<Option<BlobId>, Error> {
    text.as_deref().map(named_snapshot).transpose()
}
