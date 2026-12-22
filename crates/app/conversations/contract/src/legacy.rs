use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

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
