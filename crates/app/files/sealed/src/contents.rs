//! Files receives only the key for ordinary user files, not the account folder key that opens
//! program settings. The signed chain carries a separately authenticated predecessor for each.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use files_contract::delivery::State;
use sha2::{Digest, Sha256};

use crate::crypt::{self, Folder, Secret};
use crate::{FilesHost, Keyed, Opened, PAGE, fault};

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

/// The keys a walk down a folder's chain opened before: the next walk ends where it meets them.
pub(crate) struct Walked<'a>(Option<&'a BTreeMap<u64, Secret>>);

impl<'a> Walked<'a> {
    pub(crate) fn new(keys: Option<&'a BTreeMap<u64, Secret>>) -> Self {
        Self(keys)
    }

    pub(crate) fn links_from(&self, epoch: u64) -> u64 {
        let newest = self.0.and_then(|keys| keys.last_key_value());
        let below = newest.map(|(at, _)| *at).filter(|at| *at < epoch);
        epoch
            .saturating_sub(u64::from(PAGE))
            .max(below.unwrap_or(0))
            + 1
    }

    pub(crate) fn below(&self, epoch: u64, key: &Secret) -> Option<BTreeMap<u64, Secret>> {
        let keys = self.0.filter(|keys| keys.get(&epoch) == Some(key))?;
        Some(keys.range(..epoch).map(|(at, key)| (*at, *key)).collect())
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
        before: Option<&Self>,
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
        let before = before.filter(|before| before.is_of(&network, &state.folder));
        let walked = Walked::new(before.map(|before| &before.keys));
        while epoch > 0 {
            if let Some(below) = walked.below(epoch, &key) {
                keys.extend(below);
                break;
            }
            let from = walked.links_from(epoch);
            let limit = epoch - from + 1;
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

    pub fn is_of(&self, network: &[u8], folder: &str) -> bool {
        (self.network.as_slice(), self.state.folder.as_str()) == (network, folder)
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
            keyed: Keyed::Personal(self),
            folder: self.state.folder.clone(),
            epoch,
            key,
            names,
        })
    }
}

#[cfg(test)]
#[test]
fn a_walk_down_the_chain_ends_at_the_keys_opened_before() {
    let page = u64::from(PAGE);
    let nothing = Walked::new(None);
    assert_eq!(nothing.links_from(page * 3), page * 2 + 1);
    assert_eq!(nothing.links_from(5), 1);
    let opened: BTreeMap<u64, Secret> = (0..=4).map(|at| (at, [at as u8; 32])).collect();
    let walked = Walked::new(Some(&opened));
    assert_eq!(walked.links_from(6), 5, "the links above what is opened");
    assert_eq!(walked.below(6, &[6; 32]), None);
    let below = walked.below(4, &[4; 32]).unwrap();
    assert_eq!(below.into_keys().collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_eq!(walked.below(4, &[9; 32]), None, "another folder's key");
    assert_eq!(walked.links_from(4), 1);
}
