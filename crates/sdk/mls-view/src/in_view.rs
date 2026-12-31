//! A view, or a program's notifier, as mls-view's device: its store is mls-keys' (`Store`), and its
//! submits, frames its seated key signs, keep this device among its account's others.
use error::Error;
use futures::StreamExt as _;
use view::methods::{KeepDevice, Submit, Submitted, refusal};
use view::prelude::*;

use crate::Device;
use crate::recovery::Opened;

impl Device for Host {
    const KIND: identity_contract::DeviceKind = identity_contract::DeviceKind::Person;

    async fn chain_id(&self) -> Result<String, Error> {
        let mut sessions = self.subscribe::<HostSession>(());
        while let Some(session) = sessions.next().await {
            let chain_id = session?.chain_id;
            if !chain_id.is_empty() {
                return Ok(chain_id);
            }
        }
        let closed = "the app stopped before it said which network this is";
        Err(Error::new(refusal::REQUEST_CLOSED, closed))
    }

    async fn submit(&self, op: identity_contract::Op) -> Result<(), Error> {
        let host = self.unfelt();
        let keeps_devices = host.hosted().await.is_some_and(|app| app.keeps_devices());
        let answered = match keeps_devices {
            true => host.ask::<KeepDevice>(program::abi::encode(&op)).await?,
            false => host.ask::<Submit<identity_contract::Contract>>(op).await?,
        };
        match answered {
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
