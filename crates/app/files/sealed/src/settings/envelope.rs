//! A setting is one file of its program's personal folder, under the folder's ordinary name, wrap
//! and segment envelopes, named in a reserved namespace that no user file takes.
use std::collections::BTreeMap;
use std::ops::Range;

use error::Error;
use files_contract::delivery::State;
use files_contract::sealed::{EPOCH, WRAP};
use files_contract::{BlobId, CHUNK_SIZE, Change, Content, EntryInfo, Node};
use rand_core::CryptoRng;

use super::{Batch, Entry, Value};
use crate::crypt::{self, Folder, Secret};
use crate::{NAME, fault, segments};

const PREFIX: &str = "\0settings/";

#[derive(PartialEq, Eq)]
pub struct Keys {
    pub network: Vec<u8>,
    pub state: State,
    pub keys: BTreeMap<u64, Secret>,
}

pub struct Put {
    path: String,
    meta: BTreeMap<String, String>,
    size: u64,
    chunks: Range<usize>,
}

pub struct Download {
    pub id: String,
    pub entry: Entry,
    dek: Secret,
    size: u64,
}

fn corrupt() -> Error {
    fault("cannot authenticate this setting")
}

fn bytes<const N: usize>(random: &mut impl CryptoRng) -> [u8; N] {
    let mut bytes = [0; N];
    random.fill_bytes(&mut bytes);
    bytes
}

impl Keys {
    pub fn folder(&self) -> Folder<'_> {
        Folder {
            network: &self.network,
            path: &self.state.folder,
        }
    }

    pub fn key(&self, epoch: u64) -> Result<&Secret, Error> {
        self.keys
            .get(&epoch)
            .ok_or_else(|| fault("missing folder epoch"))
    }

    pub fn seal(
        &self,
        batch: &Batch,
        random: &mut impl CryptoRng,
    ) -> Result<(Vec<Vec<u8>>, Vec<Put>), Error> {
        let folder = self.folder();
        let epoch = self.state.personal.epoch;
        let key = self.key(epoch)?;
        let ids = folder.name_key(self.key(0)?).ok_or_else(corrupt)?;
        let names = folder.name_key(key).ok_or_else(corrupt)?;
        let mut chunks = Vec::new();
        let mut puts = Vec::new();
        for (entry, value) in &batch.values {
            let encoded = borsh::to_vec(entry).map_err(fault)?;
            let name = format!("{PREFIX}{}", crypt::hex(&encoded));
            let id = folder.name_id(&ids, &name).ok_or_else(corrupt)?;
            let sealed = folder
                .seal_name(&names, bytes(random), &id, &name)
                .ok_or_else(corrupt)?;
            let dek: Secret = bytes(random);
            let wrap = folder
                .wrap(key, bytes(random), epoch, &id, &dek)
                .ok_or_else(corrupt)?;
            let meta = BTreeMap::from([
                (EPOCH.into(), epoch.to_string()),
                (NAME.into(), sealed),
                (WRAP.into(), wrap),
            ]);
            let plain = borsh::to_vec(value).map_err(fault)?;
            let first = chunks.len();
            let parts = plain.chunks(segments::SEGMENT as usize);
            let count = parts.len();
            for (index, part) in parts.enumerate() {
                let last = index + 1 == count;
                let segment = segments::seal(&dek, index as u64, last, part);
                chunks.push(segment.map_err(|_| corrupt())?);
            }
            puts.push(Put {
                path: format!("{}/{id}", folder.path),
                meta,
                size: segments::sealed_size(plain.len() as u64),
                chunks: first..chunks.len(),
            });
        }
        Ok((chunks, puts))
    }

    pub fn download(&self, id: &str, entry: EntryInfo) -> Result<Option<Download>, Error> {
        let Node::File { size, .. } = entry.node else {
            return Ok(None);
        };
        let meta = entry.meta;
        let Some(sealed) = meta.get(NAME) else {
            return Ok(None);
        };
        let epoch = meta
            .get(EPOCH)
            .and_then(|value| value.parse().ok())
            .ok_or_else(corrupt)?;
        let folder = self.folder();
        let key = self.key(epoch)?;
        let names = folder.name_key(key).ok_or_else(corrupt)?;
        let Some(name) = folder.open_name(&names, id, sealed) else {
            return Ok(None);
        };
        let Some(encoded) = name.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        let ids = folder.name_key(self.key(0)?).ok_or_else(corrupt)?;
        if folder.name_id(&ids, &name).as_deref() != Some(id) {
            return Err(corrupt());
        }
        let encoded = crypt::unhex(encoded).ok_or_else(corrupt)?;
        let entry = borsh::from_slice(&encoded).map_err(|_| corrupt())?;
        let wrap = meta.get(WRAP).ok_or_else(corrupt)?;
        let dek = folder.unwrap(key, epoch, id, wrap).ok_or_else(corrupt)?;
        Ok(Some(Download {
            id: id.into(),
            entry,
            dek,
            size,
        }))
    }
}

pub fn changes(puts: Vec<Put>, ids: &[BlobId]) -> Result<Vec<Change>, Error> {
    if puts.last().map(|put| put.chunks.end) != Some(ids.len()) {
        return Err(fault("the host stored another number of chunks"));
    }
    puts.into_iter()
        .map(|put| {
            let chunks = ids.get(put.chunks).ok_or_else(corrupt)?.to_vec();
            Ok(Change::Put {
                path: put.path,
                exec: false,
                meta: put.meta,
                content: Content::Chunks {
                    size: put.size,
                    chunks,
                },
            })
        })
        .collect()
}

impl Download {
    pub fn chunks(&self) -> u64 {
        self.size.div_ceil(CHUNK_SIZE)
    }

    pub fn open(&self, chunks: &[Vec<u8>]) -> Result<Value, Error> {
        let mut plain = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            let last = index + 1 == chunks.len();
            let segment = segments::open(&self.dek, index as u64, last, chunk);
            plain.extend(segment.map_err(|_| corrupt())?);
        }
        if segments::sealed_size(plain.len() as u64) != self.size {
            return Err(corrupt());
        }
        borsh::from_slice(&plain).map_err(|_| corrupt())
    }
}
