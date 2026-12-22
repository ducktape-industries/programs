use crate::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::{Item, Map};

pub const ACCOUNT_KEYS: Map<(String, AccountNumber), AccountKey> = Map::new("mls-account-key/");
pub const ACCOUNT_UPLOADS: Map<(String, AccountNumber, u64), (u64, Vec<u8>)> =
    Map::new("mls-account-upload/");
pub const SWEPT: Item<Swept> = Item::new("mls-swept");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Swept {
    pub seq: u64,
    pub after_room: Option<String>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct AccountKey {
    pub devices: String,
    pub epoch: u64,
    pub mls_signature_key: [u8; 32],
    pub sealed: Vec<u8>,
    pub uploads: u64,
    pub retired: bool,
}
