//! The connected node's catalog of first-party apps, a page at a time, and the put of the code of
//! the apps a view names from the node's own archive.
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
/// or the pack listed it (`Packed::blob`, `len`), which the host puts from the node's archive under
/// the kind the pack gives it; answered once the blobs program holds it.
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
}
