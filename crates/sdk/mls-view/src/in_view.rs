//! A view as mls-view's device: its store is mls-keys' (`Store`), and its submits, frames its
//! seated key signs, publish the device entry.
use error::Error;
use view::methods::{ChainStatus, Submit, Submitted};
use view::prelude::*;

use crate::Device;
use crate::recovery::Opened;

impl Device for Host {
    const KIND: identity_contract::DeviceKind = identity_contract::DeviceKind::Person;

    async fn chain_id(&self) -> Result<String, Error> {
        Ok(self.ask::<ChainStatus>(()).await?.chain_id)
    }

    async fn submit(&self, op: identity_contract::Op) -> Result<(), Error> {
        let asked = self.unfelt().ask::<Submit<identity_contract::Contract>>(op);
        match asked.await? {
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
