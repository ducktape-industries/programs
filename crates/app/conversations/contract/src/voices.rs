//! A voice: a file a message attaches that its recorder marked as one with how long it is, and
//! what the program seated at transcripts wrote down of it, as `Voices` answers it.
use ::program::BlobId;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use transcripts_trait::{SOUND_MS, Said};

use crate::message::Attachment;

pub const SOUND_LEVELS: &str = "sound.levels";

/// A voice the message at `seq` attaches, the blobs its bytes are in, in order, as transcripts
/// names a sound, and what became of writing it down: null where nobody asked for its words, off
/// where no computer of the network writes voices down.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    pub seq: u64,
    pub file: Attachment,
    pub sound: Vec<BlobId>,
    pub said: Option<Open<Said>>,
}
