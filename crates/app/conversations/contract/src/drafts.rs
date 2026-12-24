use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct DraftWrite {
    pub place: [u8; 32],
    pub over: Option<u64>,
    pub sealed: Option<Vec<u8>>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct KeptDraft {
    pub at: u64,
    pub sealed: Vec<u8>,
}
