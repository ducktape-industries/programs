//! A folder key proves continuity across rotations without publishing the key or signing with
//! an account secret. Clients keep the candidate until the corresponding state is confirmed.
use error::Error;
use files_contract::delivery::{Admission, FolderKey, Personal, REKEY, Rotation, State};
use hkdf::Hkdf;
use mldsa::SigningKey;
use rand_core::CryptoRng;
use sha2::Sha256;

use crate::crypt::{Folder, NONCE, Secret};
use crate::fault;

#[cfg(test)]
mod tests;

pub struct Key<'a> {
    folder: Folder<'a>,
    secret: Secret,
}

impl<'a> Key<'a> {
    pub fn generate(folder: Folder<'a>, random: &mut impl CryptoRng) -> Self {
        let mut secret = Secret::default();
        random.fill_bytes(&mut secret);
        Self { folder, secret }
    }

    pub fn secret(&self) -> &Secret {
        &self.secret
    }

    fn signing_key(&self) -> Result<SigningKey, Error> {
        let mut seed = [0; mldsa::SEED_LEN];
        let context = crate::crypt::context(&[self.folder.network, self.folder.path.as_bytes()]);
        Hkdf::<Sha256>::new(Some(REKEY), &self.secret)
            .expand(&context, &mut seed)
            .map_err(|_| fault("invalid key derivation length"))?;
        Ok(SigningKey::from_seed(&seed))
    }

    pub fn restore(network: &'a [u8], state: &'a State, secret: Secret) -> Result<Self, Error> {
        let key = Self {
            folder: Folder {
                network,
                path: &state.folder,
            },
            secret,
        };
        if state.personal.verifier != key.signing_key()?.public_key() {
            return Err(fault("this key does not open the current folder"));
        }
        Ok(key)
    }

    pub fn establish(&self, account: u64, device: &Admission) -> Result<FolderKey, Error> {
        let key = self.signing_key()?;
        let mut first = FolderKey {
            verifier: key.public_key(),
            proof: Vec::new(),
        };
        let signed = first.statement(self.folder.network, self.folder.path, account, device);
        first.proof = key.sign(REKEY, &signed);
        Ok(first)
    }

    pub fn rotate(
        &self,
        previous: &Personal,
        device: &Admission,
        random: &mut impl CryptoRng,
    ) -> Result<(Self, Rotation), Error> {
        let old = self.signing_key()?;
        if previous.verifier != old.public_key() {
            return Err(fault("the previous key does not match this epoch"));
        }
        let folder = Folder {
            network: self.folder.network,
            path: self.folder.path,
        };
        let next = Self::generate(folder, random);
        let mut nonce = [0; NONCE];
        random.fill_bytes(&mut nonce);
        let folder = self
            .folder
            .chain(&next.secret, nonce, previous.epoch, &self.secret)
            .ok_or_else(|| fault("cannot seal the previous folder key"))?;
        let content_key = |root| {
            self.folder
                .contents_key(root)
                .ok_or_else(|| fault("cannot derive user files key"))
        };
        random.fill_bytes(&mut nonce);
        let contents = self
            .folder
            .chain(
                &content_key(&next.secret)?,
                nonce,
                previous.epoch,
                &content_key(&self.secret)?,
            )
            .ok_or_else(|| fault("cannot seal the previous user files key"))?;
        let chain = borsh::to_vec(&crate::contents::Link { folder, contents }).map_err(fault)?;
        let new = next.signing_key()?;
        let mut change = Rotation {
            verifier: new.public_key(),
            chain,
            proof: Vec::new(),
            next_proof: Vec::new(),
        };
        let signed = change.statement(self.folder.network, self.folder.path, previous, device);
        change.proof = old.sign(REKEY, &signed);
        change.next_proof = new.sign(REKEY, &signed);
        Ok((next, change))
    }
}
