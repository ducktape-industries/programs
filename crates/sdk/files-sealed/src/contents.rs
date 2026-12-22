//! Files receives only the key for ordinary user files, not the account folder key that opens
//! program settings. The signed chain carries a separately authenticated predecessor for each.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use files_contract::delivery::State;
use sha2::{Digest, Sha256};

use crate::crypt::{self, Folder, Secret};
use crate::{FilesHost, Opened, PAGE, Source, fault};

pub const CHANGED: &str = "files-seal/personal";

pub fn slot(state: &State) -> String {
    let label = crypt::context(&[
        state.folder.as_bytes(),
        &state.personal.account.to_le_bytes(),
    ]);
    format!("{CHANGED}/{}", crypt::hex(&Sha256::digest(label)))
}

#[derive(BorshSerialize, BorshDeserialize)]
pub struct Contents {
    verifier: [u8; 32],
    epoch: u64,
    key: Secret,
}

impl Contents {
    pub fn for_folder(folder: &Folder<'_>, state: &State, root: &Secret) -> Result<Self, Error> {
        Ok(Self {
            verifier: Sha256::digest(&state.personal.verifier).into(),
            epoch: state.personal.epoch,
            key: folder
                .contents_key(root)
                .ok_or_else(|| fault("cannot derive the user files key"))?,
        })
    }

    pub fn opens(&self, state: &State) -> bool {
        let verifier: [u8; 32] = Sha256::digest(&state.personal.verifier).into();
        self.epoch == state.personal.epoch && self.verifier == verifier && !state.rotation_needed
    }
}

#[derive(BorshSerialize, BorshDeserialize)]
pub struct Link {
    pub(crate) folder: Vec<u8>,
    pub(crate) contents: Vec<u8>,
}

impl Link {
    pub fn previous(folder: &Folder<'_>, key: &Secret, epoch: u64, bytes: &[u8]) -> Option<Secret> {
        let link = Self::try_from_slice(bytes).ok()?;
        let previous = folder.unchain(key, epoch, &link.folder)?;
        let contents = folder.contents_key(key)?;
        let old = folder.unchain(&contents, epoch, &link.contents)?;
        (old == folder.contents_key(&previous)?).then_some(previous)
    }
}

pub struct History {
    state: State,
    pub(crate) network: Vec<u8>,
    pub(crate) keys: BTreeMap<u64, Secret>,
}

impl History {
    pub async fn read<H: FilesHost>(
        host: &H,
        network: Vec<u8>,
        state: &State,
        current: Contents,
    ) -> Result<Self, Error> {
        if !current.opens(state) {
            return Err(fault("no user files key for this epoch"));
        }
        let folder = Folder {
            network: &network,
            path: &state.folder,
        };
        let mut epoch = current.epoch;
        let mut key = current.key;
        let mut keys = BTreeMap::from([(epoch, key)]);
        while epoch > 0 {
            let limit = u64::from(PAGE).min(epoch);
            let from = epoch - limit + 1;
            let links = host
                .query(files_contract::ask::Chain {
                    path: state.folder.clone(),
                    from,
                    limit: limit as u32,
                })
                .await?;
            if links.len() != limit as usize {
                return Err(fault("incomplete user files key chain"));
            }
            for (at, bytes) in links.into_iter().rev() {
                if at != epoch {
                    return Err(fault("out of order user files key chain"));
                }
                let link: Link =
                    borsh::from_slice(&bytes).map_err(|_| fault("invalid user files key chain"))?;
                epoch -= 1;
                key = folder
                    .unchain(&key, epoch, &link.contents)
                    .ok_or_else(|| fault("cannot open previous user files key"))?;
                keys.insert(epoch, key);
            }
        }
        Ok(Self {
            state: state.clone(),
            network,
            keys,
        })
    }

    pub fn matches(&self, network: &[u8], state: &State) -> bool {
        self.network == network && &self.state == state
    }

    pub fn opened<H: FilesHost>(&self) -> Result<Opened<'_, H>, Error> {
        let epoch = self.state.personal.epoch;
        let folder = Folder {
            network: &self.network,
            path: &self.state.folder,
        };
        let names = self
            .keys
            .get(&0)
            .and_then(|first| folder.name_key(first))
            .ok_or_else(|| fault("no initial user files key"))?;
        let key = *self
            .keys
            .get(&epoch)
            .ok_or_else(|| fault("no current user files key"))?;
        Ok(Opened {
            source: Source::Personal(self),
            folder: self.state.folder.clone(),
            epoch,
            key,
            names,
        })
    }
}
