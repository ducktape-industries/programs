//! The computers of a network, as the role answers them, and who votes for those that validate.
use ::program::AccountNumber;
use abi::carrier::Runs;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// Each computer of the network has a row under this and its node's key, kept as `store::Map` keys one. A
/// halo reads there whether another halo's computer is one of the network, and nothing of what it holds.
pub const COMPUTERS: &str = "m/";

/// Which computers are asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WhichComputers {
    All,
    /// Those that vote now.
    Validators,
    /// Those whose signatures the blocks of this epoch carry.
    Epoch,
    /// By their nodes' keys.
    These(Vec<Vec<u8>>),
}

/// All there is of one computer of the network.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Computer {
    /// Its node's key.
    pub key: Vec<u8>,
    /// None for one that left and still signs the blocks of this epoch.
    pub role: Option<Role>,
    /// Where its node answers, if anywhere.
    pub address: Option<String>,
    /// The host:port the others reach it at, empty for one they meet by its key.
    pub halo: String,
    /// Whether the blocks of this epoch carry its signature.
    pub signs: bool,
    /// What its node says it can do.
    pub speaks: Vec<String>,
    /// What its node says it runs, none before it said so.
    pub runs: Option<Open<Runs>>,
    /// Of a resident: how it stands before a vote that would make it a validator.
    pub seating: Option<Open<Seating>>,
}

/// What a node says of itself while it leads no browser to where it is, not even one a public link brings:
/// its network has a web address, where such links are read (core's `carrier::valset`).
pub const BROWSERS_BY_ADDRESS: &str = "browsers-by-address";

impl Computer {
    pub fn says(&self, name: &str) -> bool {
        self.speaks.iter().any(|said| said == name)
    }

    pub fn validates(&self) -> bool {
        self.role == Some(Role::Validator)
    }

    pub fn is_a_member(&self) -> bool {
        self.role.is_some()
    }

    /// Whether a vote could make it a validator now.
    pub fn could_validate(&self) -> bool {
        let seating = self.seating.as_ref().and_then(Open::read);
        seating.is_some_and(|seating| seating.refused.is_none())
    }
}

/// Who votes for a validator, by the account its computer is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Voter {
    pub key: Vec<u8>,
    /// The account the key sits on.
    pub computer: Option<AccountNumber>,
    /// None where the node's own key alone votes for it.
    pub votes: Option<AccountNumber>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Role {
    Validator,
    Resident,
}

/// How a resident stands before a vote that would seat it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Seating {
    /// Why the vote for it is refused now.
    pub refused: Option<String>,
    /// The last block at which its node said that it follows the network.
    pub caught_up: Option<u64>,
    /// The block from which its word is waited for, while a vote for it is open.
    pub awaited: Option<u64>,
}
