//! A file a message attaches: the meta that says which message it was put for, and one row of the files
//! a conversation's messages hold, as `AttachedIn` answers them.
use ::program::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::message::Attachment;

pub const PUT_FOR: &str = "source.message";

/// A file the message at `seq` attaches, and the blobs its bytes are in, in order: the same for two
/// files of the same bytes, and what a commit to files puts to attach them again.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct AttachedIn {
    pub seq: u64,
    pub file: Attachment,
    pub chunks: Vec<BlobId>,
}
