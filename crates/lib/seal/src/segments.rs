//! A file's bytes under a key of its own, in segments that each fill a chunk of files once sealed: what
//! an encrypted folder keeps and what a sealed message attaches. A segment is XChaCha20-Poly1305 under
//! the file's key, its nonce its place and its AAD that place and whether it is the last, so none is
//! moved, left out or put after the end unseen. A key seals one file and no other.
use crate::{KEY, NONCE, Refused, open_bytes, seal_bytes};

const TAG: u64 = 16;
/// The bytes of a whole segment once sealed, files' chunk.
pub const SEALED: u64 = 1 << 20;
/// The bytes of the file in a whole segment.
pub const SEGMENT: u64 = SEALED - TAG;

const ENVELOPE: &[u8] = b"files sealed 1";

pub fn count(size: u64) -> u64 {
    size.div_ceil(SEGMENT)
}

/// How many of a file of `size` bytes stand in segment `index`.
pub fn length(size: u64, index: u64) -> u64 {
    size.saturating_sub(index.saturating_mul(SEGMENT))
        .min(SEGMENT)
}

pub fn sealed_size(size: u64) -> u64 {
    size + count(size) * TAG
}

pub fn plain_size(sealed: u64) -> Option<u64> {
    sealed.checked_sub(sealed.div_ceil(SEALED) * TAG)
}

fn nonce(index: u64) -> [u8; NONCE] {
    let mut nonce = [0; NONCE];
    nonce[..8].copy_from_slice(&index.to_le_bytes());
    nonce
}

fn bound_to(index: u64, last: bool) -> Vec<u8> {
    let mut joined = Vec::new();
    for part in [ENVELOPE, &index.to_le_bytes(), &[u8::from(last)]] {
        joined.extend_from_slice(&(part.len() as u64).to_le_bytes());
        joined.extend_from_slice(part);
    }
    joined
}

pub fn seal(key: &[u8; KEY], index: u64, last: bool, plain: &[u8]) -> Result<Vec<u8>, Refused> {
    seal_bytes(key, &nonce(index), &bound_to(index, last), plain)
}

pub fn open(key: &[u8; KEY], index: u64, last: bool, sealed: &[u8]) -> Result<Vec<u8>, Refused> {
    open_bytes(key, &nonce(index), &bound_to(index, last), sealed)
}
