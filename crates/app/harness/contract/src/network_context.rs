use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// One section's text, or one agent's entry in a section of entries (its key the agent's number).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextPiece {
    pub section: String,
    pub key: String,
    pub text: String,
}
