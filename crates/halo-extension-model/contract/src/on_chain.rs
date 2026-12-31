//! The shapes of the ops and queries a published model signed an account in by, each of which model
//! refuses now: a sign-in goes over halo (`crate::sign_in`), and what named them can still be read.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Registered;
use crate::sign_in::Opening;

/// Why the op and the query of the key that opened a screenshot are refused.
pub const NO_OPENER: &str =
    "no picture is sealed to the computers that answer models, so no key opens one";

pub const GONE: &str = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Joining {
    New { way: String, label: String },
    Again { name: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SignIn {
    pub number: u64,
    pub opener: u64,
    pub helper: Option<u64>,
    pub node: Vec<u8>,
    pub provider: String,
    pub way: String,
    pub name: String,
    pub stage: Stage,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stage {
    Opening,
    Open {
        page: Opening,
        refused: Option<String>,
    },
    Finishing {
        page: Opening,
        returned: String,
    },
    SignedIn(Registered),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SignInReport {
    Opened(Opening),
    SignedIn(Vec<u8>),
    Refused(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Login {
    pub to: [u8; 32],
    pub named: Option<Named>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Named {
    Sealed(Vec<u8>),
    Unnamed(String),
}
