//! A mail sealed as email's contract says: its content key for the mailbox's readers (and a letter's
//! wrapped to the carrier too), its envelope and each part of its body under that key, every piece bound
//! to the network, the program, the address, the mail and its place in it. A letter that an app is to send
//! is sealed on the device where whom it goes to is typed (`slip`), and its carrier writes the rest.
use abi::{BlobId, HashKind};
use email_contract::{
    BODY, Bound, ENVELOPE, Envelope, Filling, ID, MAILBOX, MailboxId, PART, Sealed, SealedWith,
    Slip, Under, What, item,
};
use seal::{Refused, hybrid, open_bytes, seal_bytes};
use thing_keys::{At, SCHEME, seal_to};

pub const KEY: usize = seal::KEY;
pub const RANDOM: usize = KEY + WRAP;
/// The random bytes a wrap takes.
pub const WRAP: usize = hybrid::RANDOM;
/// The random bytes a letter for an app takes: its id, its content key, and what wraps that key twice.
pub const SLIP_RANDOM: usize = ID + KEY + 2 * WRAP;
const TAG: usize = 16;

/// Where a mail is kept: all that every piece of it is bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept<'a> {
    pub network: &'a [u8],
    pub program: &'a str,
    pub address: &'a str,
    pub mail: [u8; ID],
}

/// What anybody seals a mail's content key to.
#[derive(Clone, Copy, Debug)]
pub enum To<'a> {
    /// The current version of the key of this mailbox, one whose readers and key are its own.
    Under {
        mailbox: MailboxId,
        under: &'a Under,
    },
    /// A mailbox's own key by its number, from before it had one at the role `encryption`.
    Mailbox { key: u32, public: &'a [u8] },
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

    pub fn mail(
        &self,
        to: To,
        envelope: &Envelope,
        body: Vec<u8>,
        random: &[u8; RANDOM],
    ) -> Result<Made, Refused> {
        let (content, wrap) = random.split_at(KEY);
        let content = <[u8; KEY]>::try_from(content).expect("RANDOM begins with KEY bytes");
        let wrap = <[u8; WRAP]>::try_from(wrap).expect("RANDOM ends with WRAP bytes");
        let key = match to {
            To::Under { mailbox, under } => {
                let sealed = self.for_its_readers(mailbox, under, &content, wrap)?;
                (under.version, sealed)
            }
            To::Mailbox { key, public } => {
                let what = What::ToMailbox { key };
                (key, self.wrap(public, what, &content, wrap)?)
            }
        };
        self.under(content, key, envelope, body)
    }

    fn for_its_readers(
        &self,
        mailbox: MailboxId,
        under: &Under,
        content: &[u8; KEY],
        random: [u8; WRAP],
    ) -> Result<Vec<u8>, Refused> {
        if under.scheme != SCHEME {
            return Err(Refused::NoSealingKey);
        }
        let at = At {
            network: self.network,
            bound_to: &under.bound_to,
            kind: MAILBOX,
            id: &mailbox.to_string(),
            version: under.version,
        };
        seal_to(&under.public, &at, &item(&self.mail), content, random)
    }

    pub fn under(
        &self,
        content: [u8; KEY],
        key: (u32, Vec<u8>),
        envelope: &Envelope,
        mut body: Vec<u8>,
    ) -> Result<Made, Refused> {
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
        let sealed = Sealed {
            id: self.mail,
            key: key.0,
            content: key.1,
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

fn taken<const N: usize>(random: &mut &[u8]) -> [u8; N] {
    let (taken, rest) = random
        .split_first_chunk()
        .expect("SLIP_RANDOM is all a letter for an app takes");
    *random = rest;
    *taken
}

/// One letter for an app, sealed with what email answers of the address it goes from. The random bytes make
/// its key and its id, so they are drawn anew for each.
pub fn slip(
    with: &SealedWith,
    filling: &Filling,
    random: &[u8; SLIP_RANDOM],
) -> Result<Slip, Refused> {
    let mut random = random.as_slice();
    let id = taken::<ID>(&mut random);
    let content = taken::<KEY>(&mut random);
    let kept = Kept {
        network: &with.network,
        program: &with.program,
        address: &with.address,
        mail: id,
    };
    let for_readers =
        kept.for_its_readers(with.mailbox, &with.under, &content, taken(&mut random))?;
    let to_carrier = kept.wrap(&with.opens, What::ToCarrier, &content, taken(&mut random))?;
    Ok(Slip {
        id,
        key: with.under.version,
        content: for_readers,
        to_carrier,
        filling: kept.seal(&content, What::Filling, &abi::encode(filling))?,
    })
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
