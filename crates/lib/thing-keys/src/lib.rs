//! The keys of a thing that several accounts open, as bytes. Each version of its key is sealed to every
//! opener's account (`copy`) and seals the version before it (`back`); a text is encrypted under one, by
//! an opener with the key itself and by anybody with its public half (`seal_to`).
#[cfg(test)]
mod tests;
mod versions;
mod words;

use borsh::BorshSerialize;
use hkdf::Hkdf;
pub use seal::Refused;
use seal::{account, hybrid, open_bytes, seal_bytes};
use sha2::Sha256;
pub use versions::{Link, back_from};
pub use words::{Lent, Words, notice_of};

pub const SCHEME: &str = account::SCHEME;
pub const KEY: usize = seal::KEY;
pub const NONCE: usize = seal::NONCE;
pub const RANDOM: usize = hybrid::RANDOM;
pub const PUBLIC: usize = hybrid::PUBLIC;
pub const COPY: usize = hybrid::SEALED;
pub const UNDER_A_KEY: usize = NONCE + KEY + TAG;
const TAG: usize = 16;

const PUBLIC_LABEL: &[u8] = b"encryption/key/1/x-wing";
const SECRET_LABEL: &[u8] = b"encryption/key/1/secret";
const COPY_LABEL: &str = "encryption/copy/1";
const BACK_LABEL: &str = "encryption/back/1";
const TEXT_LABEL: &str = "encryption/text/1";
const BROUGHT_LABEL: &str = "encryption/brought/1";
const AN_OPENERS: u8 = 0;
const ANYBODYS: u8 = 1;

/// Which version of which thing. Every sealed byte is bound to it, so none opens as another program's or
/// another thing's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize)]
pub struct At<'a> {
    pub network: &'a [u8],
    pub bound_to: &'a str,
    pub kind: &'a str,
    pub id: &'a str,
    pub version: u32,
}

/// Whose copy it is: the version of the account's key it is sealed to, with that one's public half.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reader<'a> {
    pub account: u64,
    pub under: u32,
    pub public: &'a [u8],
}

impl At<'_> {
    fn info(&self, label: &str, about: &impl BorshSerialize) -> Vec<u8> {
        borsh::to_vec(&(label, self, about)).expect("writing to memory does not fail")
    }

    pub fn copy_label(&self) -> Vec<u8> {
        self.info(COPY_LABEL, &())
    }
}

fn derived(secret: &[u8; KEY], label: &[u8]) -> [u8; KEY] {
    let mut key = [0; KEY];
    let made = Hkdf::<Sha256>::new(None, secret).expand(label, &mut key);
    made.expect("32 bytes are one HKDF block");
    key
}

/// The key of one version of a thing.
#[derive(Clone, PartialEq, Eq)]
pub struct ThingKey([u8; KEY]);

impl ThingKey {
    pub fn new(secret: [u8; KEY]) -> Self {
        ThingKey(secret)
    }

    pub fn secret(&self) -> &[u8; KEY] {
        &self.0
    }

    fn opening(&self) -> hybrid::Opening {
        hybrid::Opening::of(derived(&self.0, PUBLIC_LABEL))
    }

    pub fn public(&self) -> Vec<u8> {
        self.opening().sealing_key()
    }

    pub fn copy(&self, at: &At, to: &Reader, random: [u8; RANDOM]) -> Result<Vec<u8>, Refused> {
        let sealed_for = account::At {
            network: at.network,
            account: to.account,
            version: to.under,
            label: &at.copy_label(),
        };
        account::seal(to.public, &sealed_for, &self.0, random)
    }

    fn seal(&self, info: &[u8], plain: &[u8], nonce: [u8; NONCE]) -> Result<Vec<u8>, Refused> {
        let sealed = seal_bytes(&derived(&self.0, SECRET_LABEL), &nonce, info, plain)?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    fn unseal(&self, info: &[u8], sealed: &[u8]) -> Result<Vec<u8>, Refused> {
        let (nonce, body) = sealed.split_first_chunk().ok_or(Refused::Unopenable)?;
        open_bytes(&derived(&self.0, SECRET_LABEL), nonce, info, body)
    }

    fn unseal_key(&self, info: &[u8], sealed: &[u8]) -> Result<[u8; KEY], Refused> {
        let opened = self.unseal(info, sealed)?;
        <[u8; KEY]>::try_from(opened.as_slice()).map_err(|_| Refused::Unopenable)
    }

    pub fn back(&self, at: &At, before: &ThingKey, nonce: [u8; NONCE]) -> Result<Vec<u8>, Refused> {
        self.seal(&at.info(BACK_LABEL, &()), &before.0, nonce)
    }

    pub fn before(&self, at: &At, back: &[u8]) -> Result<ThingKey, Refused> {
        self.unseal_key(&at.info(BACK_LABEL, &()), back)
            .map(ThingKey)
    }

    pub fn bring(
        &self,
        at: &At,
        name: &str,
        key: &[u8; KEY],
        nonce: [u8; NONCE],
    ) -> Result<Vec<u8>, Refused> {
        self.seal(&at.info(BROUGHT_LABEL, &name), key, nonce)
    }

    pub fn brought(&self, at: &At, name: &str, sealed: &[u8]) -> Result<[u8; KEY], Refused> {
        self.unseal_key(&at.info(BROUGHT_LABEL, &name), sealed)
    }

    pub fn encrypt(
        &self,
        at: &At,
        item: &str,
        plain: &[u8],
        nonce: [u8; NONCE],
    ) -> Result<Vec<u8>, Refused> {
        let sealed = self.seal(&at.info(TEXT_LABEL, &item), plain, nonce)?;
        Ok([[AN_OPENERS].as_slice(), &sealed].concat())
    }

    pub fn decrypt(&self, at: &At, item: &str, sealed: &[u8]) -> Result<Vec<u8>, Refused> {
        let info = at.info(TEXT_LABEL, &item);
        match sealed.split_first() {
            Some((&AN_OPENERS, sealed)) => self.unseal(&info, sealed),
            Some((&ANYBODYS, sealed)) => self.opening().open_bytes(sealed, &info),
            _ => Err(Refused::Unopenable),
        }
    }
}

pub fn seal_to(
    public: &[u8],
    at: &At,
    item: &str,
    plain: &[u8],
    random: [u8; RANDOM],
) -> Result<Vec<u8>, Refused> {
    let sealed = hybrid::seal(public, plain, &at.info(TEXT_LABEL, &item), random)?;
    Ok([[ANYBODYS].as_slice(), &sealed].concat())
}
