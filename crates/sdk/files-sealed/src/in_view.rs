//! A view as a sealed folder's device: its files ops go through the view's submit, and a text it
//! keeps on the device outside its snapshot lies sealed under the device's own key.
use error::Error;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use mls_view::mls_keys;

use crate::{FilesHost, NAMES};

impl FilesHost for Host {
    async fn submit_files(&self, op: files_contract::Op) -> Result<Vec<u8>, Error> {
        match self.ask::<Submit<::files_contract::Contract>>(op).await? {
            Submitted::Applied { output, .. } => Ok(output),
            Submitted::Refused { refusal, .. } => Err(refusal),
            Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
        }
    }
}

pub async fn keep_sealed(host: &Host, label: &str, plain: &[u8]) -> Result<(), Error> {
    mls_keys::keep_sealed(host, NAMES.state_key, label, plain).await
}

pub async fn kept_sealed(host: &Host, label: &str) -> Result<Option<Vec<u8>>, Error> {
    mls_keys::kept_sealed(host, NAMES.state_key, label).await
}
