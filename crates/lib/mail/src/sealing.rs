//! A mail sealed as email's contract says: its content key wrapped to the mailbox (and a letter's to
//! the carrier), its envelope and each part of its body under that key, every piece bound to the
//! network, the program, the address, the mail and its place in it.
use abi::{BlobId, HashKind};
use email_contract::{BODY, Bound, ENVELOPE, Envelope, ID, PART, Sealed, What};
use seal::{Refused, hybrid, open_bytes, seal_bytes};

pub const KEY: usize = seal::KEY;
/// The random bytes a mail takes: its content key, and what wraps it to the mailbox.
pub const RANDOM: usize = KEY + WRAP;
/// The random bytes a wrap takes.
pub const WRAP: usize = hybrid::RANDOM;
const TAG: usize = 16;

/// Where a mail is kept: all that every piece of it is bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept<'a> {
    pub network: &'a [u8],
    pub program: &'a str,
    pub address: &'a str,
    pub mail: [u8; ID],
}

/// A mailbox's key by its number.
#[derive(Clone, Copy, Debug)]
pub struct Mailbox<'a> {
    pub key: u32,
    pub public: &'a [u8],
}

pub struct Made {
    pub sealed: Sealed,
    pub parts: Vec<Vec<u8>>,
    pub content: [u8; KEY],
}

impl Kept<'_> {
    fn bound(&self, what: What) -> Vec<u8> {
        Bound::of(self.network, self.program, self.address, self.mail, what).bytes()
    }

    pub fn seal(&self, content: &[u8; KEY], what: What, plain: &[u8]) -> Result<Vec<u8>, Refused> {
        seal_bytes(content, &what.nonce(), &self.bound(what), plain)
    }

    pub fn open(&self, content: &[u8; KEY], what: What, sealed: &[u8]) -> Result<Vec<u8>, Refused> {
        open_bytes(content, &what.nonce(), &self.bound(what), sealed)
    }

    pub fn wrap(
        &self,
        public: &[u8],
        what: What,
        content: &[u8; KEY],
        random: [u8; WRAP],
    ) -> Result<Vec<u8>, Refused> {
        hybrid::seal(public, content, &self.bound(what), random)
    }

    pub fn unwrap(
        &self,
        secret: [u8; KEY],
        what: What,
        wrapped: &[u8],
    ) -> Result<[u8; KEY], Refused> {
        hybrid::Opening::of(secret).open(wrapped, &self.bound(what))
    }

    /// Seals `body` from its end and lets go of each part as it goes, so a large one stands once.
    pub fn mail(
        &self,
        to: Mailbox,
        envelope: &Envelope,
        mut body: Vec<u8>,
        random: &[u8; RANDOM],
    ) -> Result<Made, Refused> {
        let (content, wrap) = random.split_at(KEY);
        let content = <[u8; KEY]>::try_from(content).expect("RANDOM begins with KEY bytes");
        let wrap = <[u8; WRAP]>::try_from(wrap).expect("RANDOM ends with WRAP bytes");
        let size = body.len() as u64;
        let mut parts = Vec::with_capacity(body.len().div_ceil(PART));
        while !body.is_empty() {
            let part = (body.len() - 1) / PART;
            let begins = part * PART;
            let what = What::Body { part: part as u32 };
            parts.push(self.seal(&content, what, &body[begins..])?);
            body.truncate(begins);
            body.shrink_to_fit();
        }
        parts.reverse();
        let to_mailbox = What::ToMailbox { key: to.key };
        let sealed = Sealed {
            id: self.mail,
            key: to.key,
            content: self.wrap(to.public, to_mailbox, &content, wrap)?,
            envelope: self.seal(&content, What::Envelope, &fitted(envelope))?,
            body: parts.iter().map(|part| blob_of(part)).collect(),
            size,
        };
        Ok(Made {
            sealed,
            parts,
            content,
        })
    }

    pub fn content(&self, secret: [u8; KEY], sealed: &Sealed) -> Result<[u8; KEY], Refused> {
        let to_mailbox = What::ToMailbox { key: sealed.key };
        self.unwrap(secret, to_mailbox, &sealed.content)
    }

    pub fn envelope(&self, content: &[u8; KEY], sealed: &Sealed) -> Result<Envelope, Refused> {
        let plain = self.open(content, What::Envelope, &sealed.envelope)?;
        abi::decode(&plain).map_err(|_| Refused::Unopenable)
    }

    pub fn body(
        &self,
        content: &[u8; KEY],
        parts: &[impl AsRef<[u8]>],
    ) -> Result<Vec<u8>, Refused> {
        let mut body = Vec::with_capacity(parts.len() * PART);
        for (sealed, part) in parts.iter().zip(0..) {
            body.extend(self.open(content, What::Body { part }, sealed.as_ref())?);
        }
        Ok(body)
    }
}

pub fn public_of(secret: [u8; KEY]) -> Vec<u8> {
    hybrid::Opening::of(secret).sealing_key()
}

/// The id the network keeps a sealed part under.
pub fn blob_of(part: &[u8]) -> BlobId {
    let framed = blob::frame(BODY, part).expect("BODY is a blob's kind");
    blob::id_of(HashKind::Sha256, &framed).expect("a sha256 id has no collision to refuse")
}

fn cut(text: &mut String, most: usize) {
    if text.len() > most {
        let end = text.floor_char_boundary(most);
        text.truncate(end);
    }
}

/// An envelope as long as its row takes: its words are cut, then those it went to beyond the first.
fn fitted(envelope: &Envelope) -> Vec<u8> {
    const LINE: usize = 1 << 10;
    let room = ENVELOPE - TAG;
    let mut envelope = envelope.clone();
    let lines = [
        &mut envelope.from.name,
        &mut envelope.from.address,
        &mut envelope.subject,
        &mut envelope.first_words,
    ];
    lines.into_iter().for_each(|line| cut(line, LINE));
    for person in &mut envelope.to {
        cut(&mut person.name, LINE);
        cut(&mut person.address, LINE);
    }
    let mut written = abi::encode(&envelope);
    while written.len() > room {
        envelope.to.pop();
        written = abi::encode(&envelope);
    }
    written
}

#[cfg(test)]
#[path = "tests/sealing.rs"]
mod tests;
