//! What a write sent on to a linked room's peer is called, and the message it is about.
use crate::SentWrite;

impl SentWrite {
    pub fn message_id(&self) -> Option<&str> {
        match self {
            SentWrite::Edit { message_id }
            | SentWrite::Delete { message_id }
            | SentWrite::Reaction { message_id, .. } => Some(message_id),
            SentWrite::Seat { .. } | SentWrite::Seats => None,
        }
    }

    pub fn named(&self) -> &'static str {
        match self {
            SentWrite::Edit { .. } => "an edit of it",
            SentWrite::Delete { .. } => "its delete",
            SentWrite::Reaction { .. } => "a reaction to it",
            SentWrite::Seat { .. } => "a seat",
            SentWrite::Seats => "the room's seats",
        }
    }
}
