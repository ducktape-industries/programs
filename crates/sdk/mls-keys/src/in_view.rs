//! A view's host as the store of the member it keeps: its clock is the tip block's time, its
//! randomness seeds it, its view store keeps the member and its secrets, and `store.turn` is its
//! turn across this program's instances.
use error::Error;
use futures::StreamExt as _;
use view::methods::{self, ChainFacts, FactsAsk, HostRandom, StoreSet, StoreTurn};
use view::prelude::*;

use crate::Store;
use crate::kept::fault;

impl Store for Host {
    type Turn = std::pin::Pin<Box<dyn futures::Stream<Item = Result<(), Error>>>>;

    async fn time(&self) -> Result<u64, Error> {
        let tip_only = FactsAsk {
            before: None,
            limit: 1,
        };
        let page = self.ask::<ChainFacts>(tip_only).await?;
        let tip = (page.blocks.into_iter().next())
            .ok_or_else(|| fault("the node lists no block facts at its tip"))?;
        Ok(tip.time)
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
        let made = Store::random32(self).await?;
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

    fn log(&self, line: &str) {
        Host::log(self, line);
    }
}
