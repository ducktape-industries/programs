//! A view as mls-view's device: its store keeps the member and its secrets, its randomness seeds it,
//! its seated key signs the device entry and its submits publish it.
use error::Error;
use view::methods::{ChainStatus, HostRandom, KeySign, Signing, Submit, Submitted};
use view::prelude::*;

use crate::{Device, Status, fault};

impl Device for Host {
    const KIND: identity::DeviceKind = identity::DeviceKind::Person;

    async fn status(&self) -> Result<Status, Error> {
        let status = self.ask::<ChainStatus>(()).await?;
        Ok(Status {
            time: status.time,
            chain_id: status.chain_id,
        })
    }

    async fn random32(&self) -> Result<[u8; 32], Error> {
        let drawn = self.ask::<HostRandom>(32).await?;
        drawn
            .try_into()
            .map_err(|_| fault("host.random answered another length"))
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        if let Some(kept) = view::store::secret_get::<[u8; 32]>(self, name).await? {
            return Ok(kept);
        }
        let made = self.random32().await?;
        view::store::secret_set(self, name, Some(&made)).await?;
        Ok(made)
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        view::store::get::<Vec<u8>>(self, name).await
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        view::store::set(self, name, Some(&value));
        Ok(())
    }

    async fn sign(&self, purpose: &str, message: Vec<u8>) -> Result<Vec<u8>, Error> {
        let signing = Signing {
            purpose: purpose.into(),
            message,
        };
        self.ask::<KeySign>(signing).await
    }

    async fn submit(&self, op: identity::Op) -> Result<(), Error> {
        match self.ask::<Submit<identity::Identity>>(op).await? {
            Submitted::Applied { .. } => Ok(()),
            Submitted::Refused { refusal, .. } => Err(refusal),
            Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
        }
    }

    async fn query<A: program::Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        Host::query(self, ask).await
    }

    fn log(&self, line: &str) {
        Host::log(self, line);
    }
}
