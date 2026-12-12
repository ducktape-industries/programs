//! A view's host as the store of the member it keeps (its clock the tip block's time, its view
//! store the member and its secrets, `store.turn` its turn across instances), and `Hosted`, the
//! member the app host holds for a program, asked over `key.mls` in place of keeping one.
use error::Error;
use futures::StreamExt as _;
use view::methods::{
    self, ChainFacts, FactsAsk, HostRandom, KeyMls, KeyMlsTurn, KeysAsk, StoreSet, StoreTurn,
};
use view::prelude::*;

use crate::kept::fault;
use crate::{Ending, Store, Transport};

/// One program's member as the app host holds it, asked over `key.mls` and `key.mls_turn`.
#[derive(Clone)]
pub struct Hosted {
    host: Host,
    program: String,
}

impl Hosted {
    pub async fn open(host: &Host, program: &str) -> Result<Self, Error> {
        if !mls_member::random::seeded() {
            mls_member::random::seed(Store::random32(host).await?);
        }
        Ok(Hosted {
            host: host.clone(),
            program: program.to_owned(),
        })
    }
}

/// A held `key.mls_turn`: the host ends the turn and saves the member when it is dropped.
pub struct HostedTurn(std::pin::Pin<Box<dyn futures::Stream<Item = Result<(), Error>>>>);

impl Ending for HostedTurn {
    async fn end(self) -> Result<(), Error> {
        drop(self.0);
        Ok(())
    }
}

impl Transport for Hosted {
    type Turn = HostedTurn;

    async fn ask(&self, call: Vec<u8>) -> Result<Vec<u8>, Error> {
        let program = self.program.clone();
        self.host.ask::<KeyMls>(KeysAsk { program, call }).await
    }

    async fn turn(&self) -> Result<HostedTurn, Error> {
        let mut turn = self.host.subscribe::<KeyMlsTurn>(self.program.clone());
        match turn.next().await {
            Some(Ok(())) => Ok(HostedTurn(Box::pin(turn))),
            Some(Err(refusal)) => Err(refusal),
            None => Err(fault("the host ended the member's turn before it was held")),
        }
    }
}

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
