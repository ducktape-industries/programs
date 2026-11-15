//! What this device keeps of its sealed rooms, sealed under one key from the secret store:
//! XChaCha20-Poly1305 with the store key as associated data, a fresh nonce before each body.
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};

const NONCE: usize = 24;

pub(crate) fn seal(key: &[u8; 32], nonce: [u8; NONCE], label: &str, plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(&Key::from(*key));
    let payload = Payload {
        msg: plain,
        aad: label.as_bytes(),
    };
    let sealed = cipher.encrypt(&XNonce::from(nonce), payload).ok()?;
    Some([nonce.as_slice(), &sealed].concat())
}

pub(crate) fn open(key: &[u8; 32], label: &str, kept: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = kept.split_at_checked(NONCE)?;
    let nonce: [u8; NONCE] = nonce.try_into().ok()?;
    let cipher = XChaCha20Poly1305::new(&Key::from(*key));
    let payload = Payload {
        msg: sealed,
        aad: label.as_bytes(),
    };
    cipher.decrypt(&XNonce::from(nonce), payload).ok()
}
