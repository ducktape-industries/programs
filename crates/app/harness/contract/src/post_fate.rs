//! What becomes of a post that somebody read as its agent wrote it, for whoever shows those words
//! until its message stands in their place or it is known that none will.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::LiveFeed;

/// A post by the message it becomes, and the feed it was heard at. One that the chain told of has none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostHeard {
    pub message: String,
    pub feed: Option<LiveFeed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum PostFate {
    Forms,
    Posted,
    Failed,
    Withdrawn,
    BrokeOff,
}
