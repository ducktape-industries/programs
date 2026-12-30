//! How somebody comes in: by an invite, whose word its secret signs over the key it lets in, or by a
//! code shown on their new device, which another device of theirs answers.
use abi::Scheme;
use abi::kernel::identity::{INVITE_NAMESPACE, InviteUse};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, unauthorized};

pub const ASKING_PLACES: u64 = 32 * 32 * 32;

/// One side's message of the SPAKE2 exchange between a device that asks to join and one that lets it.
pub const HELLO_BYTES: usize = 33;

pub const LONGEST_SEALED_CONSENT: usize = 4 + 48 + 8 + 8 + 4 + 16_224 + 16;

/// A request to join as it was made: its number, no other's ever, and the place it stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub request: u64,
    pub place: u64,
}

/// A key that asks to join an account, and how many answers its request took of those it takes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asking {
    pub request: u64,
    pub key: Vec<u8>,
    pub scheme: Scheme,
    pub hello: Vec<u8>,
    pub answered: u32,
    pub takes: u32,
}

/// What a device answers one that asks to join: its half of the exchange, and a sealed [`crate::Consent`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskingAnswer {
    pub hello: Vec<u8>,
    pub sealed: Vec<u8>,
}

pub fn invite_proven(
    ctx: &ExecCtx,
    invite: &[u8],
    scheme: Scheme,
    key: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let bound = InviteUse {
        network: ctx.env().chain_id.clone(),
        scheme,
        key,
    };
    let proven = ctx.verify(
        Scheme::Ed25519,
        invite,
        INVITE_NAMESPACE,
        bound.preimage(),
        proof,
    )?;
    match proven {
        true => Ok(()),
        false => Err(unauthorized(
            "the invite's proof does not verify: sign this key with the secret the invite text carries",
        )),
    }
}

#[test]
fn an_invites_word_reads_as_a_node_of_any_age_signs_it() {
    let bound = InviteUse {
        network: b"home".to_vec(),
        scheme: Scheme::Ed25519,
        key: vec![7; 32],
    };
    let signed = [&[4, 0, 0, 0][..], b"home", &[0], &[32, 0, 0, 0], &[7; 32]];
    assert_eq!(bound.preimage(), signed.concat());
    assert_eq!(INVITE_NAMESPACE, b"ducktape:identity:invite");
}

#[cfg(test)]
mod tests {
    use abi::kernel::identity::Consent;

    use super::*;

    fn key_and_proof(scheme: Scheme) -> (usize, usize) {
        match scheme {
            Scheme::Ed25519 => (32, 64),
            Scheme::Secp256k1 | Scheme::Secp256r1 => (33, 64),
            Scheme::Bls12381 => (48, 96),
            Scheme::MlDsa65 => (1_952, 3_309),
            Scheme::SlhDsaSha2_192s => (48, 16_224),
        }
    }

    #[test]
    fn the_longest_sealed_consent_is_the_one_of_the_scheme_with_the_longest_proof() {
        const CIPHER_TAG: usize = 16;
        let sealed = |scheme| {
            let (key, proof) = key_and_proof(scheme);
            let consent = Consent {
                key: vec![0; key],
                account: 1,
                expires_at: u64::MAX,
                proof: vec![0; proof],
            };
            abi::encode(&consent).len() + CIPHER_TAG
        };
        let longest = [
            Scheme::Ed25519,
            Scheme::Secp256k1,
            Scheme::Secp256r1,
            Scheme::Bls12381,
            Scheme::MlDsa65,
            Scheme::SlhDsaSha2_192s,
        ]
        .map(sealed)
        .into_iter()
        .max();
        assert_eq!(longest, Some(LONGEST_SEALED_CONSENT));
    }
}
