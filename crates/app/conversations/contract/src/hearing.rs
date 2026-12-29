//! An account that hears a place.
use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use messaging_trait::Hears;
pub use resource_trait::{Hearing, Level};
use serde::{Deserialize, Serialize};

/// An account that hears a resource's top level, with what it hears there.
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
pub struct Hearer {
    pub account: AccountNumber,
    pub hears: Hears,
    pub listening: bool,
}
