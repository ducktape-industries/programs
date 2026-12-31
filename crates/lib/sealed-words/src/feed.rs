//! An encrypted answer heard as it forms: the bytes a computer says as it comes, under a key that it drew
//! for this one answer. The first frame ([`Begun`]) says how to get at that key, and every other one is
//! words encrypted with it, the lines of `model_wire::forming` as a feed in the clear says them.
use borsh::{BorshDeserialize, BorshSerialize};
use encryption_role::Sealed;
use seal::segments;

#[cfg(test)]
mod tests;

const LENGTH: usize = 4;

pub type Key = [u8; 32];

/// How a feed begins: its key as the thing's own devices open it, under the name `item`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Begun {
    pub item: String,
    pub key: Sealed,
}

fn framed(bytes: &[u8]) -> Vec<u8> {
    let length = u32::try_from(bytes.len()).expect("a frame is under 4 GiB");
    [&length.to_le_bytes(), bytes].concat()
}

/// Says a feed.
pub struct Telling {
    key: Key,
    frames: u64,
}

impl Telling {
    /// The feed's first bytes, and what says the rest. `key` is the one `begun` holds encrypted, and says no
    /// other feed.
    pub fn begin(key: Key, begun: &Begun) -> (Vec<u8>, Telling) {
        let first = borsh::to_vec(begun).expect("how a feed begins writes to memory");
        (framed(&first), Telling { key, frames: 0 })
    }

    pub fn say(&mut self, words: &[u8]) -> Vec<u8> {
        let sealed = segments::seal(&self.key, self.frames, false, words);
        self.frames += 1;
        framed(&sealed.expect("a frame is encrypted"))
    }
}

/// Reads whole frames back off a stream's bytes, cut anywhere.
#[derive(Default)]
pub struct Frames {
    begun: Vec<u8>,
}

impl Frames {
    pub fn read(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.begun.extend_from_slice(bytes);
        let mut frames = Vec::new();
        while let Some((length, rest)) = self.begun.split_first_chunk::<LENGTH>() {
            let length = u32::from_le_bytes(*length) as usize;
            if rest.len() < length {
                break;
            }
            frames.push(rest[..length].to_vec());
            self.begun.drain(..LENGTH + length);
        }
        frames
    }
}

/// Hears a feed whose key is known.
pub struct Hearing {
    key: Key,
    frames: u64,
}

impl Begun {
    pub fn read(frame: &[u8]) -> Option<Begun> {
        borsh::from_slice(frame).ok()
    }
}

impl Hearing {
    pub fn by(key: Key) -> Hearing {
        Hearing { key, frames: 0 }
    }

    /// The words of a frame. None for one that is none of this feed, after which none of it is heard any
    /// more.
    pub fn read(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let words = segments::open(&self.key, self.frames, false, frame).ok()?;
        self.frames += 1;
        Some(words)
    }
}
