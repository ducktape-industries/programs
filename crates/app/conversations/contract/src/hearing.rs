use ::program::AccountNumber;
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
    Copy,
    PartialEq,
    Eq,
)]
pub enum Level {
    All,
    Mentions,
    Off,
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
pub struct Hearing {
    pub owner: Option<AccountNumber>,
    pub level: Level,
}

/// What an account hears in a place, by its own choice there or by the place's default.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
pub enum Hears {
    /// It chose Listen: every top-level post.
    Listens,
    /// It owns the place and hears it whole by the place's default.
    Whole,
    /// It chose nothing there and hears its mentions.
    Unchosen,
    /// It chose mentions only.
    Mentions,
    /// It turned the place off.
    Off,
}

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
