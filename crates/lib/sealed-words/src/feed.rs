//! An encrypted answer heard as it forms: the bytes a computer says as it comes, for whoever has the key
//! that an app told it beside the words. The first frame ([`Begun`]) says how to get at that key, and every
//! other one is encrypted with it. The key is drawn for one telling, and `salt` for one answer to it, since
//! the same telling may reach the computer twice.
use borsh::{BorshDeserialize, BorshSerialize};
use encryption_role::Sealed;
use seal::segments;
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

const NAMED: &[u8] = b"sealed-words feed 1";
const LENGTH: usize = 4;

pub type Key = [u8; 32];

/// How a feed begins: its key as the thing's own devices open it, under the name `item`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Begun {
    pub item: String,
    pub key: Sealed,
    pub salt: [u8; 32],
}

/// What a feed says once it has begun.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Said {
    /// The words so far, as whoever answers in the clear says them on a feed.
    Words(Vec<u8>) = 0,
    /// The whole answer, for whoever lands it, in the words of the one who answers. The last there is.
    Answer(Vec<u8>) = 1,
}

impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Said::Words(words) => write!(f, "Words({} bytes)", words.len()),
            Said::Answer(answer) => write!(f, "Answer({} bytes)", answer.len()),
        }
    }
}

/// Whether a feed that begins with `bytes` is one of these. One in the clear begins with a line, which holds
/// no zero byte, and the last byte of the length here is one, since how a feed begins is short.
pub fn is_encrypted(bytes: &[u8]) -> Option<bool> {
    let length = bytes.first_chunk::<LENGTH>()?;
    Some(length[LENGTH - 1] == 0)
}

fn framed(bytes: &[u8]) -> Vec<u8> {
    let length = u32::try_from(bytes.len()).expect("a frame is under 4 GiB");
    [&length.to_le_bytes(), bytes].concat()
}

fn of_this_answer(key: &Key, salt: &[u8; 32]) -> Key {
    let hashed = [NAMED, key, salt];
    let key = hashed.iter().fold(Sha256::new(), Sha256::chain_update);
    key.finalize().into()
}

/// Says a feed.
pub struct Telling {
    key: Key,
    frames: u64,
}

impl Telling {
    /// The feed's first bytes, and what says the rest. `key` is the one `begun` holds encrypted.
    pub fn begin(key: &Key, begun: &Begun) -> (Vec<u8>, Telling) {
        let first = borsh::to_vec(begun).expect("how a feed begins writes to memory");
        let telling = Telling {
            key: of_this_answer(key, &begun.salt),
            frames: 0,
        };
        (framed(&first), telling)
    }

    pub fn say(&mut self, said: &Said) -> Vec<u8> {
        let plain = borsh::to_vec(said).expect("what a feed says writes to memory");
        let sealed = segments::seal(&self.key, self.frames, false, &plain);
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

    pub fn hears(&self, key: &Key) -> Hearing {
        Hearing {
            key: of_this_answer(key, &self.salt),
            frames: 0,
        }
    }
}

impl Hearing {
    /// None for a frame that is none of this feed, after which none of it is heard any more.
    pub fn read(&mut self, frame: &[u8]) -> Option<Said> {
        let plain = segments::open(&self.key, self.frames, false, frame).ok()?;
        self.frames += 1;
        borsh::from_slice(&plain).ok()
    }
}
