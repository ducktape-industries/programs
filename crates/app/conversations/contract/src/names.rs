use ::program::ProgramId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum Name {
    StoredAs(ProgramId),
    Now(ProgramId),
}
