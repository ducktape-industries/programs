//! A one-use recipient for a personal folder key. The request authenticates the complete destination.
use error::Error;
use files_contract::delivery::{Envelope, Kem, Recipient, Request};
use hkdf::Hkdf;
use ml_kem::kem::{Decapsulate, Encapsulate, KeyExport};
use ml_kem::{Seed, SharedKey, ml_kem_768, ml_kem_1024};
use rand_core::CryptoRng;
use sha2::Sha256;

use crate::crypt::{NONCE, Secret, open, seal};
use crate::fault;

#[cfg(test)]
mod tests;

pub struct ReceivingKey {
    kind: Kem,
    seed: Seed,
}

impl ReceivingKey {
    pub fn generate(kind: Kem, random: &mut impl CryptoRng) -> Self {
        let mut seed = Seed::default();
        random.fill_bytes(&mut seed);
        Self { kind, seed }
    }

    pub fn restore(kind: Kem, secret: &[u8]) -> Result<Self, Error> {
        let seed = Seed::try_from(secret).map_err(|_| fault("invalid receiving key"))?;
        Ok(Self { kind, seed })
    }

    pub fn secret(&self) -> &[u8] {
        &self.seed
    }

    pub fn recipient(&self) -> Recipient {
        let public_key = match self.kind {
            Kem::MlKem768 => ml_kem_768::DecapsulationKey::from_seed(self.seed)
                .encapsulation_key()
                .to_bytes()
                .to_vec(),
            Kem::MlKem1024 => ml_kem_1024::DecapsulationKey::from_seed(self.seed)
                .encapsulation_key()
                .to_bytes()
                .to_vec(),
        };
        Recipient {
            kind: self.kind.name().to_owned(),
            public_key,
        }
    }

    fn decapsulate(&self, bytes: &[u8]) -> Result<SharedKey, Error> {
        match self.kind {
            Kem::MlKem768 => {
                let ciphertext = ml_kem_768::Ciphertext::try_from(bytes)
                    .map_err(|_| fault("invalid ML-KEM-768 ciphertext"))?;
                Ok(ml_kem_768::DecapsulationKey::from_seed(self.seed).decapsulate(&ciphertext))
            }
            Kem::MlKem1024 => {
                let ciphertext = ml_kem_1024::Ciphertext::try_from(bytes)
                    .map_err(|_| fault("invalid ML-KEM-1024 ciphertext"))?;
                Ok(ml_kem_1024::DecapsulationKey::from_seed(self.seed).decapsulate(&ciphertext))
            }
        }
    }

    pub fn receive(
        &self,
        network: &[u8],
        request: &Request,
        envelope: &Envelope,
    ) -> Result<Secret, Error> {
        if self.recipient() != request.recipient {
            return Err(fault("the requested recipient is not this receiving key"));
        }
        let shared = self.decapsulate(&envelope.encapsulation)?;
        let context = request.context(network);
        let key = wrapping_key(&shared, &context)?;
        open(&key, &context, &envelope.wrapped)
            .and_then(|plain| plain.try_into().ok())
            .ok_or_else(|| fault("folder key delivery did not authenticate"))
    }
}

fn wrapping_key(shared: &SharedKey, context: &[u8]) -> Result<Secret, Error> {
    let mut key = Secret::default();
    Hkdf::<Sha256>::new(None, shared)
        .expand(context, &mut key)
        .map_err(|_| fault("invalid wrapping key length"))?;
    Ok(key)
}

fn encapsulate(
    recipient: &Recipient,
    random: &mut impl CryptoRng,
) -> Result<(Vec<u8>, SharedKey), Error> {
    let bytes = recipient.public_key.as_slice();
    match recipient.kem() {
        Some(Kem::MlKem768) => {
            let encoded = bytes
                .try_into()
                .map_err(|_| fault("invalid ML-KEM-768 length"))?;
            let public = ml_kem_768::EncapsulationKey::new(&encoded)
                .map_err(|_| fault("invalid ML-KEM-768 key"))?;
            let (ciphertext, shared) = public.encapsulate_with_rng(random);
            Ok((ciphertext.to_vec(), shared))
        }
        Some(Kem::MlKem1024) => {
            let encoded = bytes
                .try_into()
                .map_err(|_| fault("invalid ML-KEM-1024 length"))?;
            let public = ml_kem_1024::EncapsulationKey::new(&encoded)
                .map_err(|_| fault("invalid ML-KEM-1024 key"))?;
            let (ciphertext, shared) = public.encapsulate_with_rng(random);
            Ok((ciphertext.to_vec(), shared))
        }
        None => Err(fault("unsupported folder key recipient")),
    }
}

pub fn deliver(
    network: &[u8],
    request: &Request,
    folder_key: &Secret,
    random: &mut impl CryptoRng,
) -> Result<Envelope, Error> {
    let (encapsulation, shared) = encapsulate(&request.recipient, random)?;
    let context = request.context(network);
    let key = wrapping_key(&shared, &context)?;
    let mut nonce = [0; NONCE];
    random.fill_bytes(&mut nonce);
    let wrapped = seal(&key, nonce, &context, folder_key)
        .ok_or_else(|| fault("could not wrap the folder key"))?;
    Ok(Envelope {
        encapsulation,
        wrapped,
    })
}
