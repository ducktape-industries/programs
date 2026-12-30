//! What is changed of an account that is there, and said of an agent as it is made.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Ownership, Party};

use crate::{Look, Script};

/// One change of an account. None takes away what stood there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Change {
    Name(String) = 0,
    Avatar(Option<BlobId>) = 1,
    Bio(Option<String>) = 2,
    Status(Option<String>) = 3,
    Look {
        look: Look,
        picture: Option<BlobId>,
    } = 4,
    /// Which program runs a program account, and the settings it reads.
    Script(Option<Script>) = 5,
    /// Whom a program account answers.
    Answers(Answering) = 6,
}

/// Whom an agent answers from now on: said anew, or by one more or fewer, so that what two people change
/// at the same moment both stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answering {
    Whole(Ownership) = 0,
    /// One more, or no longer this one. It changes nothing where the agent answers anyone.
    One {
        party: Party,
        answered: bool,
    } = 1,
    /// This one alone where it answered anyone, and this one too where it was narrowed before.
    NarrowedTo(Party) = 2,
}
