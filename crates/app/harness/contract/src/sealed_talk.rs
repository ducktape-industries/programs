//! An encrypted direct conversation of one person and one agent, as the `agents` trait tells it.
pub use agents_trait::{NotAnswered, SealedTalk};

/// The most bytes the notes of one encrypted conversation hold, as the agent wrote them.
pub const NOTES: usize = 16 * 1024;
