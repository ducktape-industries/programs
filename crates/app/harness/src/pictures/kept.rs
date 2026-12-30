//! A picture as its frame's row keeps it: its name, and where its bytes lie.
#![allow(deprecated)]
use ::program::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use heard_text::named_with_what_opens_it;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Picture {
    pub name: String,
    pub source: PictureSource,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum PictureSource {
    File {
        path: String,
        snapshot: BlobId,
    } = 0,
    #[deprecated(note = "no tool takes a picture of a screen; a kept one is told in words")]
    Blob {
        blob: BlobId,
        len: u64,
    } = 1,
    #[deprecated(note = "no tool takes a picture of a screen; a kept one is told in words")]
    Sealed {
        blob: BlobId,
        len: u64,
        agent: u64,
        node: Vec<u8>,
    } = 2,
    Voice {
        path: String,
        snapshot: BlobId,
        sound: Vec<BlobId>,
    } = 3,
    /// A file whose bytes are a plain JPEG (model-wire's `plain_jpeg`), as whoever read them for the call
    /// that answered it said, with what its request needs of it.
    PlainJpeg {
        path: String,
        snapshot: BlobId,
        width: u32,
        height: u32,
        size: u64,
        chunks: Vec<BlobId>,
    } = 4,
}

impl PictureSource {
    pub(crate) fn of_a_screen(&self) -> bool {
        matches!(
            self,
            PictureSource::Blob { .. } | PictureSource::Sealed { .. }
        )
    }
}

impl Picture {
    pub(crate) fn label(&self) -> String {
        match &self.source {
            PictureSource::File { path, snapshot }
            | PictureSource::PlainJpeg { path, snapshot, .. }
            | PictureSource::Voice { path, snapshot, .. } => {
                named_with_what_opens_it(&self.name, path, snapshot)
            }
            PictureSource::Blob { blob, .. } | PictureSource::Sealed { blob, .. } => {
                format!("{} (blob {})", self.name, abi::hex(blob.digest()))
            }
        }
    }
}
