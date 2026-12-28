//! A view as a sealed folder's device: its files ops go through the view's submit, its chunks up
//! through the host's blob upload, what it writes is a file picked on the device or bytes, and a text
//! it keeps on the device outside its snapshot lies sealed under the device's own key.
use error::Error;
use files_contract::{BlobId, SealedState};
use view::methods::{
    BlobBody, FileRead, NewBlob, PutBlobs, ReadFile, StoreSecretGet, StoreSecretSet, Submit,
    Submitted,
};
use view::prelude::*;

use mls_view::mls_keys;

use crate::{FilesHost, NAMES, Plain, SecretHost, WriteHost, state};

impl FilesHost for Host {
    async fn submit_files(&self, op: files_contract::Op) -> Result<Vec<u8>, Error> {
        match self.ask::<Submit<::files_contract::Contract>>(op).await? {
            Submitted::Applied { output, .. } => Ok(output),
            Submitted::Refused { refusal, .. } => Err(refusal),
            Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
        }
    }
}

impl SecretHost for Host {
    async fn secret_at(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.ask::<StoreSecretGet>(name.to_owned()).await
    }

    async fn keep_secret(&self, name: &str, value: Option<Vec<u8>>) -> Result<(), Error> {
        self.ask::<StoreSecretSet>((name.to_owned(), value)).await
    }
}

impl WriteHost for Host {
    async fn chunk(&self, bytes: Vec<u8>) -> Result<BlobId, Error> {
        let blob = NewBlob {
            kind: files_contract::CHUNK.into(),
            body: BlobBody::Bytes(bytes),
        };
        let put = self.put(PutBlobs { blobs: vec![blob] }).await?;
        let id = put.into_iter().next().map(BlobId::Sha256);
        id.ok_or_else(|| crate::fault("the host stored no chunk"))
    }

    async fn landed(
        &self,
        op: files_contract::Op,
        folder: &str,
        done: impl Fn(&SealedState) -> bool,
    ) -> Result<Option<SealedState>, Error> {
        let shown = async || Ok::<_, Error>(state(self, folder).await?.filter(&done));
        Host::landed::<::files_contract::Contract, _>(self, op, shown).await
    }
}

pub enum Source {
    Picked { file: u64, size: u64 },
    Bytes(Vec<u8>),
}

impl Plain<Host> for Source {
    fn size(&self) -> u64 {
        match self {
            Source::Picked { size, .. } => *size,
            Source::Bytes(bytes) => bytes.len() as u64,
        }
    }

    async fn read(&self, host: &Host, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        match self {
            Source::Picked { file, .. } => {
                let asked = ReadFile {
                    file: *file,
                    offset,
                    len,
                };
                host.ask::<FileRead>(asked).await
            }
            Source::Bytes(bytes) => Ok(bytes[offset as usize..(offset + len) as usize].to_vec()),
        }
    }
}

pub async fn keep_sealed(host: &Host, label: &str, plain: &[u8]) -> Result<(), Error> {
    mls_keys::keep_sealed(host, NAMES.state_key, label, plain).await
}

pub async fn kept_sealed(host: &Host, label: &str) -> Result<Option<Vec<u8>>, Error> {
    mls_keys::kept_sealed(host, NAMES.state_key, label).await
}
