//! Current node-local storage: physical disk and workspace bytes, the blob log's accounting and a
//! cursor-paged count of logical state per namespace.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct StorageAsk {
    pub namespace_after: Option<String>,
    pub namespace_limit: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct StoragePage {
    pub node_key: Vec<u8>,
    pub observed_at_ms: u64,
    pub tip_height: u64,
    pub disk: Option<Disk>,
    pub workspace: Vec<WorkspaceEntry>,
    pub blobs: BlobLog,
    pub namespaces: NamespacePage,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Disk {
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct WorkspaceEntry {
    pub name: String,
    pub allocated_bytes: Option<u64>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BlobLog {
    pub segments: u64,
    pub segment_bytes: u64,
    pub live_bytes: u64,
    pub dead_bytes: u64,
    pub records: u64,
    pub framed_files: u64,
    pub framed_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Namespace {
    pub namespace: String,
    pub programs: Vec<String>,
    pub keys: u64,
    pub key_bytes: u64,
    pub value_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NamespacePage {
    pub total: u64,
    pub rows: Vec<Namespace>,
    pub next: Option<String>,
}
