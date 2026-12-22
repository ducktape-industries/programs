//! A view as mls-view's device: its store and clock are mls-keys' (`Store`), its seated key signs
//! the device entry and its submits publish it.
use error::Error;
use mls_keys::Store;
use view::methods::{ChainStatus, KeySign, Signing, Submit, Submitted};
use view::prelude::*;

use crate::recovery::Opened;
use crate::{Device, Status};

impl Device for Host {
    const KIND: identity_contract::DeviceKind = identity_contract::DeviceKind::Person;

    async fn status(&self) -> Result<Status, Error> {
        let status = self.ask::<ChainStatus>(()).await?;
        Ok(Status {
            time: Store::time(self).await?,
            chain_id: status.chain_id,
        })
    }

    async fn sign(&self, purpose: &str, message: Vec<u8>) -> Result<Vec<u8>, Error> {
        let signing = Signing {
            purpose: purpose.into(),
            message,
        };
        self.ask::<KeySign>(signing).await
    }

    async fn submit(&self, op: identity_contract::Op) -> Result<(), Error> {
        match self.ask::<Submit<identity_contract::Contract>>(op).await? {
            Submitted::Applied { .. } => Ok(()),
            Submitted::Refused { refusal, .. } => Err(refusal),
            Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
        }
    }

    async fn query<A: program::Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        Host::query(self, ask).await
    }

    async fn recovered(&self) -> Result<Vec<Opened>, Error> {
        let opened = view::store::secret_get(self, crate::recovery::SECRET).await?;
        Ok(opened.unwrap_or_default())
    }

    async fn seals_to_recovery_keys(&self) -> bool {
        let hosted = self.hosted().await;
        hosted.is_some_and(|hosted| hosted.signs_recovery_seals())
    }
}
