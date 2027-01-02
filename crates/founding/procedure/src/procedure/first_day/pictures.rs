//! The pictures the tutorials show: this app's own screens, each with a ring around what the words beside it
//! speak of. They stand in files, where whoever reads a page reads them, in the language the founding speaks.
//! They grow old as the screens change: docs/development.md says how they are taken again.

use std::collections::BTreeMap;

use abi::founding::Blob;
use files_contract::{CHUNK, Change, Content, Op};

use super::super::call::{self, Batch};
use super::super::pack::PICTURES;
use super::FILES;
use crate::port::{Port, Refused};

const FOLDER: &str = "/shared/tutorials";

/// One by its name in `pictures/<language>/`.
pub struct Picture(&'static str);

pub const TASK: Picture = Picture("task");
pub const REPLIES: Picture = Picture("replies");
pub const NOW: Picture = Picture("now");
pub const WAITING: Picture = Picture("waiting");

impl Picture {
    /// The paragraph that is the picture; `words` tell whoever can't see it what it shows.
    pub fn shown(&self, words: &str) -> String {
        as_is!("![{}]({})", words, path(self.0))
    }
}

fn path(name: &str) -> String {
    as_is!("{}/{}.webp", FOLDER, name)
}

/// Each as the language the founding speaks draws it. build.rs holds every language of the pack to all of them.
fn drawn() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    let language = design::sentence::spoken().language();
    PICTURES.iter().filter_map(move |(name, drawn)| {
        let (_, bytes) = drawn.iter().find(|(tag, _)| *tag == language)?;
        Some((*name, *bytes))
    })
}

/// Each is smaller than one chunk of files.
fn put((name, bytes): (&str, &[u8]), chunk: abi::BlobId) -> Change {
    Change::Put {
        path: path(name),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: bytes.len() as u64,
            chunks: vec![chunk],
        },
    }
}

/// Puts them where the pages look for them, in the frame that writes the pages.
pub async fn leave(port: &impl Port, batch: &mut Batch) -> Result<(), Refused> {
    let bytes = drawn().map(|(_, bytes)| Blob::Bytes(bytes.to_vec()));
    let chunks = call::put(port, CHUNK, bytes.collect()).await?;
    let changes = drawn()
        .zip(chunks)
        .map(|(picture, chunk)| put(picture, chunk));
    let commit = Op::Commit {
        base: None,
        message: say!(pictures_of_the_tutorials).to_owned(),
        changes: changes.collect(),
    };
    batch.add(FILES, &commit);
    Ok(())
}

#[cfg(test)]
mod tests {
    use files_contract::CHUNK_SIZE;

    use super::*;

    const MOST: u64 = 120 << 10;

    #[test]
    fn each_picture_is_a_small_webp_in_every_language() {
        const { assert!(MOST < CHUNK_SIZE) }
        for (name, drawn) in PICTURES {
            for (language, bytes) in *drawn {
                let is_webp = bytes.starts_with(b"RIFF") & bytes[8..].starts_with(b"WEBP");
                assert!(is_webp, "{language}/{name}");
                let size = bytes.len() as u64;
                assert!(size <= MOST, "{language}/{name} is {size} bytes");
            }
        }
    }
}
