//! A view as mls-view's device: its clock is the tip block's time, its store keeps the member and
//! its secrets, its randomness seeds it, its seated key signs the device entry and its submits
//! publish it.
use error::Error;
use futures::StreamExt as _;
use view::methods::{
    self, ChainFacts, ChainStatus, FactsAsk, HostRandom, KeySign, Signing, StoreSet, StoreTurn,
    Submit, Submitted,
};
use view::prelude::*;

use crate::{Device, Status, fault};

impl Device for Host {
    const KIND: identity::DeviceKind = identity::DeviceKind::Person;
    type Turn = std::pin::Pin<Box<dyn futures::Stream<Item = Result<(), Error>>>>;

    async fn status(&self) -> Result<Status, Error> {
        let status = self.ask::<ChainStatus>(()).await?;
        let tip_only = FactsAsk {
            before: None,
            limit: 1,
        };
        let page = self.ask::<ChainFacts>(tip_only).await?;
        let tip = (page.blocks.into_iter().next())
            .ok_or_else(|| fault("the node lists no block facts at its tip"))?;
        Ok(Status {
            time: tip.time,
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
        let set = (name.to_owned(), Some(methods::encode(&value)));
        self.ask::<StoreSet>(set).await
    }

    async fn shares_turns(&self) -> bool {
        let kind = <StoreTurn as methods::Method>::KIND;
        self.hosted().await.is_some_and(|hosted| hosted.has(kind))
    }

    async fn turn(&self, name: &str) -> Result<Self::Turn, Error> {
        let mut turn = self.subscribe::<StoreTurn>(name.to_owned());
        match turn.next().await {
            Some(Ok(())) => Ok(Box::pin(turn)),
            Some(Err(refusal)) => Err(refusal),
            None => Err(fault("the host ended the store turn before it was held")),
        }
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
