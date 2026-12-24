//! A row a program keeps for its account in another program's record, sealed under the folder key
//! its devices share: a name only they can make out, one for a thing whichever of them seals it
//! under that key, and bytes only they open. A device that left makes out no name made since.
use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use rand_chacha::ChaCha20Rng;
use rand_core::{Rng as _, SeedableRng as _};

use super::envelope::Keys;
use crate::crypt::NONCE;
use crate::fault;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: [u8; 32],
    pub sealed: Vec<u8>,
}

#[derive(BorshSerialize, BorshDeserialize)]
enum Envelope {
    Under { epoch: u64, bytes: Vec<u8> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unopened {
    /// Sealed under a key that replaced these.
    Newer,
    /// Not a row of this account's devices, or not whole.
    Foreign,
}

impl Keys {
    pub fn is_shared_with_the_gone(&self) -> bool {
        self.state.rotation_needed
    }

    pub fn seal_rows(
        &self,
        fresh_seed: [u8; 32],
        names_and_contents: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>,
    ) -> Result<Vec<Row>, Error> {
        let mut random = ChaCha20Rng::from_seed(fresh_seed);
        names_and_contents
            .into_iter()
            .map(|(name, contents)| {
                let mut nonce = [0; NONCE];
                random.fill_bytes(&mut nonce);
                self.seal_row(&name, &contents, nonce)
            })
            .collect()
    }

    fn seal_row(&self, name: &[u8], contents: &[u8], nonce: [u8; NONCE]) -> Result<Row, Error> {
        let folder = self.folder();
        let epoch = self.state.personal.epoch;
        let cannot = || fault("cannot seal this row");
        let key = self.key(epoch)?;
        let id = folder.row_id(key, name).ok_or_else(cannot)?;
        let bytes = folder
            .seal_row(key, nonce, epoch, &id, contents)
            .ok_or_else(cannot)?;
        let sealed = borsh::to_vec(&Envelope::Under { epoch, bytes }).map_err(fault)?;
        Ok(Row { id, sealed })
    }

    pub fn row_names(&self, name: &[u8]) -> Result<Vec<[u8; 32]>, Error> {
        let folder = self.folder();
        let under = |key| folder.row_id(key, name);
        let names = self.keys.values().rev().map(under);
        names
            .collect::<Option<_>>()
            .ok_or_else(|| fault("cannot name this row"))
    }

    pub fn open_row(&self, row: &Row) -> Result<Vec<u8>, Unopened> {
        let envelope = borsh::from_slice(&row.sealed).map_err(|_| Unopened::Foreign)?;
        let Envelope::Under { epoch, bytes } = envelope;
        if epoch > self.state.personal.epoch {
            return Err(Unopened::Newer);
        }
        let key = self.keys.get(&epoch).ok_or(Unopened::Foreign)?;
        self.folder()
            .open_row(key, epoch, &row.id, &bytes)
            .ok_or(Unopened::Foreign)
    }
}
