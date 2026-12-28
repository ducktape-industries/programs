//! A sealed folder's keys and envelopes: each epoch's folder key sealed under the
//! next, names as HMAC ids with the clear name sealed beside them, each file under a key of its own
//! wrapped under its epoch's folder key, its bytes in segments that fill a chunk each.
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use sha2::Sha256;

#[cfg(test)]
mod tests;

pub const FOLDER_KEY: &str = "files folder key";
const NAME_KEY: &[u8] = b"files name key";
const DIR_NAME: &[u8] = b"files directory name";
const ROW: &[u8] = b"files program row";
const ENVELOPE: &[u8] = b"files sealed 1";
const VERSION: u8 = 1;
pub const NONCE: usize = 24;
const TAG: u64 = 16;
pub const SEGMENT: u64 = files_contract::CHUNK_SIZE - TAG;

pub type Secret = [u8; 32];

pub(super) fn context(parts: &[&[u8]]) -> Vec<u8> {
    let mut joined = Vec::new();
    for part in parts {
        joined.extend_from_slice(&(part.len() as u64).to_le_bytes());
        joined.extend_from_slice(part);
    }
    joined
}

fn mac(key: &Secret, parts: &[&[u8]]) -> Option<Secret> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).ok()?;
    mac.update(&context(parts));
    Some(mac.finalize().into_bytes().into())
}

pub(super) fn seal(key: &Secret, nonce: [u8; NONCE], aad: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(&Key::from(*key));
    let payload = Payload { msg: plain, aad };
    let sealed = cipher.encrypt(&XNonce::from(nonce), payload).ok()?;
    Some([nonce.as_slice(), &sealed].concat())
}

pub(super) fn open(key: &Secret, aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = sealed.split_at_checked(NONCE)?;
    let nonce: [u8; NONCE] = nonce.try_into().ok()?;
    let cipher = XChaCha20Poly1305::new(&Key::from(*key));
    let payload = Payload { msg: sealed, aad };
    cipher.decrypt(&XNonce::from(nonce), payload).ok()
}

fn secret(bytes: Vec<u8>) -> Option<Secret> {
    bytes.try_into().ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    (digits.chunks(2))
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

pub struct Folder<'a> {
    pub network: &'a [u8],
    pub path: &'a str,
}

impl Folder<'_> {
    pub fn contents_key(&self, root: &Secret) -> Option<Secret> {
        mac(
            root,
            &[
                b"files personal contents",
                self.network,
                self.path.as_bytes(),
            ],
        )
    }

    pub fn name_key(&self, first: &Secret) -> Option<Secret> {
        mac(first, &[NAME_KEY, self.network, self.path.as_bytes()])
    }

    pub fn chain(
        &self,
        next: &Secret,
        nonce: [u8; NONCE],
        epoch: u64,
        key: &Secret,
    ) -> Option<Vec<u8>> {
        let aad = context(&[
            b"chain",
            self.network,
            self.path.as_bytes(),
            &epoch.to_le_bytes(),
        ]);
        seal(next, nonce, &aad, key)
    }

    pub fn unchain(&self, next: &Secret, epoch: u64, sealed: &[u8]) -> Option<Secret> {
        let aad = context(&[
            b"chain",
            self.network,
            self.path.as_bytes(),
            &epoch.to_le_bytes(),
        ]);
        secret(open(next, &aad, sealed)?)
    }

    pub fn name_id(&self, name_key: &Secret, name: &str) -> Option<String> {
        Some(hex(&mac(name_key, &[name.as_bytes()])?))
    }

    pub fn dir_name_id(&self, name_key: &Secret, dir: &str) -> Option<String> {
        Some(hex(&mac(name_key, &[DIR_NAME, dir.as_bytes()])?))
    }

    pub fn seal_name(
        &self,
        name_key: &Secret,
        nonce: [u8; NONCE],
        id: &str,
        name: &str,
    ) -> Option<String> {
        let aad = context(&[b"name", self.network, self.path.as_bytes(), id.as_bytes()]);
        Some(hex(&seal(name_key, nonce, &aad, name.as_bytes())?))
    }

    pub fn open_name(&self, name_key: &Secret, id: &str, sealed: &str) -> Option<String> {
        let aad = context(&[b"name", self.network, self.path.as_bytes(), id.as_bytes()]);
        String::from_utf8(open(name_key, &aad, &unhex(sealed)?)?).ok()
    }

    pub fn wrap(
        &self,
        key: &Secret,
        nonce: [u8; NONCE],
        epoch: u64,
        id: &str,
        dek: &Secret,
    ) -> Option<String> {
        let aad = context(&[
            b"wrap",
            self.network,
            self.path.as_bytes(),
            &epoch.to_le_bytes(),
            id.as_bytes(),
        ]);
        Some(hex(
            &[&[VERSION][..], &seal(key, nonce, &aad, dek)?].concat()
        ))
    }

    pub fn unwrap(&self, key: &Secret, epoch: u64, id: &str, wrap: &str) -> Option<Secret> {
        let aad = context(&[
            b"wrap",
            self.network,
            self.path.as_bytes(),
            &epoch.to_le_bytes(),
            id.as_bytes(),
        ]);
        let wrap = unhex(wrap)?;
        let (version, sealed) = wrap.split_first()?;
        if *version != VERSION {
            return None;
        }
        secret(open(key, &aad, sealed)?)
    }
}

impl Folder<'_> {
    pub fn row_id(&self, key: &Secret, name: &[u8]) -> Option<Secret> {
        mac(key, &[ROW, self.network, self.path.as_bytes(), name])
    }

    fn row_aad(&self, epoch: u64, id: &Secret) -> Vec<u8> {
        context(&[
            ROW,
            self.network,
            self.path.as_bytes(),
            &epoch.to_le_bytes(),
            id,
        ])
    }

    pub fn seal_row(
        &self,
        key: &Secret,
        nonce: [u8; NONCE],
        epoch: u64,
        id: &Secret,
        plain: &[u8],
    ) -> Option<Vec<u8>> {
        seal(key, nonce, &self.row_aad(epoch, id), plain)
    }

    pub fn open_row(
        &self,
        key: &Secret,
        epoch: u64,
        id: &Secret,
        sealed: &[u8],
    ) -> Option<Vec<u8>> {
        open(key, &self.row_aad(epoch, id), sealed)
    }
}

pub fn segments(size: u64) -> u64 {
    size.div_ceil(SEGMENT)
}

pub fn sealed_size(size: u64) -> u64 {
    size + segments(size) * TAG
}

pub fn plain_size(sealed: u64) -> Option<u64> {
    let chunks = sealed.div_ceil(files_contract::CHUNK_SIZE);
    sealed.checked_sub(chunks * TAG)
}

fn segment_nonce(index: u64) -> XNonce {
    let mut nonce = [0u8; NONCE];
    nonce[..8].copy_from_slice(&index.to_le_bytes());
    XNonce::from(nonce)
}

fn segment_aad(index: u64, last: bool) -> Vec<u8> {
    context(&[ENVELOPE, &index.to_le_bytes(), &[u8::from(last)]])
}

pub fn seal_segment(dek: &Secret, index: u64, last: bool, plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(&Key::from(*dek));
    let aad = segment_aad(index, last);
    let payload = Payload {
        msg: plain,
        aad: &aad,
    };
    cipher.encrypt(&segment_nonce(index), payload).ok()
}

pub fn open_segment(dek: &Secret, index: u64, last: bool, sealed: &[u8]) -> Option<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(&Key::from(*dek));
    let aad = segment_aad(index, last);
    let payload = Payload {
        msg: sealed,
        aad: &aad,
    };
    cipher.decrypt(&segment_nonce(index), payload).ok()
}
