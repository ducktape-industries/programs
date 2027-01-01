//! Kept to read earlier calls and replies. Decisions are asked and answered in approvals.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Stamp;

/// The answer recommended, in the words of the one asked, and the parts they may leave out of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Recommended {
    pub answer: String,
    /// False where nobody can take back what is done on this answer.
    pub can_be_undone: bool,
    pub parts: Vec<AnswerPart>,
}

/// One part of an answer, taken or left out by itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AnswerPart {
    pub name: String,
    /// False where nobody can take back what is done on this part.
    pub can_be_undone: bool,
}

/// What is recommended at one link a task waits on, and who wrote it when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Recommendation {
    pub link: String,
    pub recommended: Recommended,
    pub at: Stamp,
}
