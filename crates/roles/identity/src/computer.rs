//! A computer as an account: by an invite somebody made for it, or by its key alone.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// What a computer's key is told to be.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Computer {
    /// It acts as an account of its own, made the first time.
    Acts = 0,
    /// That account acts no more, its key kept.
    Stopped = 1,
    /// It came by an invite, which this uses up, and acts as an account of this name.
    Invited {
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    } = 2,
}

/// An invite that adds a computer as it was made: its key; `join`, the command the computer runs
/// with the invite's text after it in single quotes; and `line`, that command and text whole, where
/// the network made the secret, which only its maker can write otherwise.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ComputerInvite {
    pub key: Vec<u8>,
    pub join: String,
    pub line: Option<String>,
}

/// Whose computer an invite made for one brings in, and whether they say yes before it is theirs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NodeInvite {
    pub owner: AccountNumber,
    pub asks: bool,
}
