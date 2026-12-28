//! Current node-local traffic observations, with explicit lifetimes and independent cursors.
use borsh::{BorshDeserialize, BorshSerialize};

use super::node::Peer as PeerStatus;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Ask {
    pub halo_after: Option<HaloKey>,
    pub halo_limit: u32,
    pub peer_after: Option<Vec<u8>>,
    pub peer_limit: u32,
    pub egress_after: Option<String>,
    pub egress_limit: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Page {
    pub node_key: Vec<u8>,
    pub observed_at_ms: u64,
    pub node_started_at_ms: u64,
    pub node_started_at_height: u64,
    pub tip_height: u64,
    pub halo: HaloPage,
    pub peers: PeerPage,
    pub blobs: BlobTransfers,
    pub http: HttpCounts,
    pub egress: EgressPage,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HaloKey {
    pub lane: String,
    pub peer: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HaloRow {
    pub key: HaloKey,
    pub counts: HaloCounts,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HaloPage {
    pub total: HaloCounts,
    pub rows: Vec<HaloRow>,
    pub next: Option<HaloKey>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum PeerPath {
    Direct,
    Relayed,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PeerObservation {
    pub status: PeerStatus,
    pub local: bool,
    #[serde(default)]
    pub paths: Option<Vec<PeerPath>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PeerPage {
    pub total: u64,
    pub rows: Vec<PeerObservation>,
    pub next: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BlobTransfers {
    pub fetching: TransferCounts,
    pub serving: TransferCounts,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct EgressRow {
    pub service: String,
    pub counts: EgressCounts,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct EgressPage {
    pub total: EgressCounts,
    pub rows: Vec<EgressRow>,
    pub next: Option<String>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HaloCounts {
    pub bytes_received: u64,
    pub bytes_sent: u64,
    pub streams_opened: u64,
    pub streams_active: u64,
    pub datagrams_received: u64,
    pub datagrams_sent: u64,
    pub open_failures: u64,
    pub read_failures: u64,
    pub write_failures: u64,
    pub datagram_failures: u64,
    pub datagrams_dropped: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TransferCounts {
    pub started: u64,
    pub in_flight: u64,
    pub completed: u64,
    pub unserved: u64,
    pub failed: u64,
    pub superseded: u64,
    pub cancelled: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HttpCounts {
    pub requests: u64,
    pub in_flight: u64,
    pub response_heads: u64,
    pub client_errors: u64,
    pub server_errors: u64,
    pub completed: u64,
    pub body_errors: u64,
    pub cancelled: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct EgressCounts {
    pub requests: u64,
    pub in_flight: u64,
    pub response_heads: u64,
    pub completed: u64,
    pub failed: u64,
    pub cancelled: u64,
    pub client_errors: u64,
    pub server_errors: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
}
