//! Core's `light` over the hash and signature checks a program asks its host for.
use crate::{QueryCtx, Scheme};

impl ::light::Checks for QueryCtx {
    fn sha256(&self, bytes: &[u8]) -> [u8; 32] {
        QueryCtx::sha256(self, bytes)
    }

    fn ed25519(&self, key: &[u8], namespace: &[u8], message: &[u8], signature: &[u8]) -> bool {
        self.verify(Scheme::Ed25519, key, namespace, message, signature)
            .unwrap_or_default()
    }
}
