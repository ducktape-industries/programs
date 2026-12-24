//! The connected node's catalog of first-party apps, a page at a time, the put of the code of the
//! apps a view names from the node's own archive, and the core the node's release channel offers.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatalogAsk {
    pub after: Option<String>,
    pub limit: u32,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatalogPage {
    pub offered: Vec<Offered>,
    pub next: Option<String>,
}

/// One app the node's catalog offers; `code` is its blob id as `blob.get` names one.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Offered {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub roles: Vec<String>,
    pub view: bool,
    pub founded: bool,
    pub required: bool,
    pub needs: Vec<String>,
    pub needed_by: Vec<String>,
    pub code: String,
    pub code_len: u64,
    pub params: Vec<u8>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PackPage {
    pub packed: Vec<Packed>,
    pub next: Option<String>,
}

/// One blob the node's pack holds, by the pack's name for it, under the kind a network keeps it as;
/// `blob` is its id as `blob.get` names one, `len` its framed length.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Packed {
    pub name: String,
    pub kind: String,
    pub blob: String,
    pub len: u64,
}

/// What a view puts of the node's pack, each as the catalog offered it (`Offered::code`, `code_len`)
/// or the pack listed it (`Packed::blob`, `len`, `kind`), which the host puts from the node's
/// archive; answered once the blobs program holds it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatalogPut {
    pub codes: Vec<CatalogCode>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatalogCode {
    pub code: String,
    pub len: u64,
    /// The kind the pack listed it under, empty for a program's code. The node refuses one its pack
    /// holds under another.
    #[serde(default)]
    #[borsh(skip)]
    pub kind: String,
}

/// The core the connected node's release channel offers: `node` is that node's key, `executes` the
/// newest protocol version it runs itself, `commit` the build the offered binaries come from, as a
/// node that runs it tells it (`sha1:<hex>`). `platforms` is empty where the channel has nothing
/// newer than the node.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CoreOffer {
    pub node: Vec<u8>,
    pub executes: u64,
    pub commit: Option<String>,
    pub platforms: Vec<CorePlatform>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CorePlatform {
    pub name: String,
    pub node: CoreBinary,
    pub halo: CoreBinary,
}

/// One binary by its blob's id, as `blob.get` names one, and its own length, unframed.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CoreBinary {
    pub blob: String,
    pub len: u64,
}
