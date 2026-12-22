use crate::{Context, Place, Usage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostTurn {
    pub model: String,
    pub usage: Usage,
    pub context: Context,
    pub window: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostFacts {
    pub message: String,
    pub conversation: u64,
    pub bound: Option<Place>,
    pub current: bool,
    pub topic: Option<String>,
    pub turn: Option<PostTurn>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostDetails {
    pub facts: PostFacts,
    pub thinking: Option<crate::Thinking>,
}
