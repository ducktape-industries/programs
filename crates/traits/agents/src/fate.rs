//! What becomes of a post that somebody read as its agent wrote it, for whoever shows those words until
//! its message stands in their place or it is known that none will.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::LiveFeed;

/// A post by the message it becomes, and the feed it was heard at. One nobody heard has none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostHeard {
    pub message: String,
    pub feed: Option<LiveFeed>,
}

abi::words! {
    /// The last three become no message for good.
    pub enum PostFate {
        /// It may still become its message, or stands until other words of its agent take its place.
        Forms = 0,
        /// It is its message, which the program that keeps it may answer later than this.
        Posted = 1,
        Failed = 2,
        Withdrawn = 3,
        /// The reply that said it ended without it, or other words took its place.
        BrokeOff = 4,
    }
}
