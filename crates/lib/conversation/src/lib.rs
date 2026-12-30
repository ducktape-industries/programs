//! What a page and the conversation it holds say to each other, whichever program keeps the network's
//! conversations and draws them (the `messaging` role): the frame's options, notices and asks
//! (`frame`), what a sealed post's words and files are (`sealed_post`), and how a message's blocks
//! read as one document (`document`).
#[cfg(feature = "document")]
pub mod document;
pub mod frame;
mod sealed_post;

pub use sealed_post::{KeptFile, PostedFile, SealedFile, SealedPost, Unsealed};
