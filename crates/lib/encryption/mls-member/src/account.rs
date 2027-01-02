//! The account key outside MLS, for whoever holds what the account's devices keep of it: the seed
//! another key of the account is derived from, and signatures its public half checks.
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::signatures::Signer as _;
use serde::Deserialize;

use crate::{Refused, SUITE, form, key_of, refused};

const SIGNATURE: usize = 64;

pub struct AccountKey {
    signer: SignatureKeyPair,
    seed: [u8; 32],
    public: [u8; 32],
}

/// The private half as `SignatureKeyPair` writes it: Ed25519's 32-byte seed.
#[derive(Deserialize)]
struct Private {
    private: Vec<u8>,
}

impl AccountKey {
    pub fn read(held: &[u8]) -> Result<Self, Refused> {
        let held = form::read(held)?;
        let signer: SignatureKeyPair =
            serde_json::from_slice(held).map_err(refused("account key"))?;
        let Private { private } = serde_json::from_slice(held).map_err(refused("account key"))?;
        let public = key_of(signer.public())?;
        let seed = key_of(&private)?;
        Ok(AccountKey {
            signer,
            seed,
            public,
        })
    }

    pub fn public(&self) -> [u8; 32] {
        self.public
    }

    pub fn seed(&self) -> &[u8; 32] {
        &self.seed
    }

    pub fn sign(&self, message: &[u8]) -> Result<[u8; SIGNATURE], Refused> {
        let signature = self.signer.sign(message).map_err(refused("account key"))?;
        <[u8; SIGNATURE]>::try_from(signature)
            .map_err(|_| Refused("an Ed25519 signature is 64 bytes".to_owned()))
    }
}

pub fn is_signed_by(public: &[u8; 32], message: &[u8], signature: &[u8; SIGNATURE]) -> bool {
    let provider = OpenMlsRustCrypto::default();
    let scheme = SUITE.signature_algorithm();
    let checked = provider
        .crypto()
        .verify_signature(scheme, message, public, signature);
    checked.is_ok()
}

#[cfg(test)]
#[test]
fn an_account_key_kept_in_either_form_signs_as_itself_from_the_seed_it_holds() {
    let saved: [&[u8]; 2] = [
        include_bytes!("kept/account.0"),
        include_bytes!("kept/account.1"),
    ];
    for held in saved {
        let key = AccountKey::read(held).unwrap();
        assert_eq!(
            key.public().as_slice(),
            include_bytes!("kept/account.public")
        );
        let signature = key.sign(b"said").unwrap();
        assert!(is_signed_by(&key.public(), b"said", &signature));
        assert!(!is_signed_by(&key.public(), b"unsaid", &signature));
        assert!(!is_signed_by(&[1; 32], b"said", &signature));
        let halves: serde_json::Value = serde_json::from_slice(form::read(held).unwrap()).unwrap();
        let private: Vec<u8> = serde_json::from_value(halves["private"].clone()).unwrap();
        assert_eq!(key.seed().as_slice(), private);
    }
}
