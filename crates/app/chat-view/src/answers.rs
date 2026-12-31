//! What the code of other programs asks Chat's for on this device: what stands encrypted in the reader's
//! rooms with agents, under the keys those rooms have.
use chat_contract::PROGRAM;
use encryption_role::device::{Encryption, Error, Keys};
use encryption_role::{Named, Resource, Sealed};
use futures::StreamExt as _;
use identity_role::{Reference, ask};
use view::prelude::{Host, HostSession};

pub struct RoomKeys(Host);

impl From<Host> for RoomKeys {
    fn from(host: Host) -> Self {
        Self(host)
    }
}

/// The two of the direct room that `thing` is, or is something in.
fn pair(thing: &Resource) -> Option<(u64, u64)> {
    chat_contract::dm_peers(&Named::of(thing).thing.id)
}

impl RoomKeys {
    fn keys(&self) -> Keys<Host> {
        Keys(self.0.clone())
    }

    async fn agent_of(&self, thing: &Resource) -> Option<String> {
        let (one, other) = pair(thing)?;
        let session = self.0.subscribe::<HostSession>(()).next().await?.ok()?;
        let agent = match session.account == Some(one) {
            true => other,
            false => one,
        };
        let are = vec![Reference::Account(agent)];
        let known = self.0.query(ask::Who { are });
        let known = known.await.ok()?.into_iter().next()??.read()?;
        Some(known.called())
    }
}

impl Encryption for RoomKeys {
    const PROGRAM: &'static str = PROGRAM;
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);

    async fn encrypt(&self, thing: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
        self.keys().encrypt(&thing, plain).await
    }

    async fn decrypt(&self, thing: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
        self.keys().decrypt(&thing, sealed).await
    }

    async fn comes(&self, thing: Resource, version: u32) -> Result<bool, Error> {
        self.keys().comes(&thing, version).await
    }

    /// The program that asks the agents' models has them without a card: it tells the computer that
    /// answers what the person wrote to the agent, and has no screen to ask on.
    async fn lets(&self, who: &str, thing: &Resource) -> Result<bool, Error> {
        let asks_the_models = self.0.seated(harness_provider_trait::NAME).await?;
        Ok((asks_the_models.as_deref() == Some(who)) & pair(thing).is_some())
    }

    async fn called(&self, thing: &Resource) -> Option<String> {
        let agent = self.agent_of(thing).await?;
        Some(say!(conversation_with_agent, agent))
    }
}
