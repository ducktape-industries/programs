//! A view as a sealed folder's device: its files ops go through the view's submit.
use error::Error;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::FilesHost;

impl FilesHost for Host {
    async fn submit_files(&self, op: files_contract::Op) -> Result<Vec<u8>, Error> {
        match self.ask::<Submit<::files_contract::Contract>>(op).await? {
            Submitted::Applied { output, .. } => Ok(output),
            Submitted::Refused { refusal, .. } => Err(refusal),
            Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
        }
    }
}
