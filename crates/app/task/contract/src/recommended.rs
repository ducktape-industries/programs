//! What is recommended answering to a question a task waits on, and the words it is answered with. The
//! one asked signs those words, so what a screen shows them and what it posts come from here alone.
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

const TAKEN: &str = "✓";
const LEFT_OUT: &str = "✗";

impl Recommended {
    /// The lines the one asked posts: the answer, then every part with whether they took it.
    pub fn answered(&self, takes: impl Fn(&AnswerPart) -> bool) -> Vec<String> {
        let parts = self.parts.iter().map(|part| {
            let mark = match takes(part) {
                true => TAKEN,
                false => LEFT_OUT,
            };
            format!("{mark} {}", part.name)
        });
        std::iter::once(self.answer.clone()).chain(parts).collect()
    }
}
