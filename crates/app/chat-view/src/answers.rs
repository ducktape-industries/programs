//! What the code of other programs asks Chat's for on this device: what stands encrypted in the reader's
//! rooms with agents, under the keys those rooms have.
use std::rc::Rc;

use chat_contract::PROGRAM;
use encryption_role::device::{Call, Encryption, Error, Keys};
use encryption_role::{Answering, Named, Resource, Sealed, TRAIT};
use futures::StreamExt as _;
use identity_role::{Known, Nature, Reference, ask};
use view::methods::Capability;
use view::prelude::{Host, HostSession};
use view::{Answers, Asked};

/// Asks the person before another program has a text of a room, but for the one that asks the agents'
/// models: that has what is said with an agent without a card, since it tells the computer that answers what
/// the person wrote, and has no screen to ask on. It has nothing else so.
pub struct RoomAnswers {
    rooms: RoomKeys,
    of_anyone: Rc<Answering<RoomKeys>>,
}

impl Answers for RoomAnswers {
    const NAME: &'static str = <Answering<RoomKeys> as Answers>::NAME;
    const PACK: Option<&'static view::sentence::Pack> = <Answering<RoomKeys> as Answers>::PACK;
    const CAPABILITIES: &'static [Capability] = <Answering<RoomKeys> as Answers>::CAPABILITIES;

    fn new(host: Host) -> Self {
        Self {
            rooms: RoomKeys::from(host.clone()),
            of_anyone: Rc::new(Answering::new(host)),
        }
    }

    async fn answer(self: Rc<Self>, asked: Asked) -> Result<Vec<u8>, view::host::Error> {
        let (by, call) = asked.read::<(String, Call)>()?;
        if let Call::Decrypt { thing, sealed } = call
            && by == TRAIT
            && self.rooms.is_for_a_model(&asked.from, &thing).await?
        {
            return Ok(self.rooms.decrypt(thing, sealed).await?);
        }
        self.of_anyone.clone().answer(asked).await
    }
}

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

    /// The agent whose room with the reader `thing` is in, by what the network says of the other one there.
    async fn agent_of(&self, thing: &Resource) -> Result<Option<Known>, Error> {
        let Some((one, other)) = pair(thing) else {
            return Ok(None);
        };
        let session = self.0.subscribe::<HostSession>(()).next().await;
        let session = session.transpose()?.unwrap_or_default();
        let agent = match session.account == Some(one) {
            true => other,
            false => one,
        };
        let are = vec![Reference::Account(agent)];
        let known = self.0.query(ask::Who { are }).await?.into_iter();
        let mut known = known.flatten().filter_map(|known| known.read());
        Ok(known.find(|known| matches!(known.nature(), Some(Nature::Agent { .. }))))
    }

    /// Whether `who` asks the agents' models and `thing` is in a room with an agent. Refused where that
    /// could not be read: the ask is, too, and no card asks the person instead.
    async fn is_for_a_model(&self, who: &str, thing: &Resource) -> Result<bool, Error> {
        let asks_the_models = self.0.seated(harness_provider_trait::NAME).await?;
        if asks_the_models.as_deref() != Some(who) {
            return Ok(false);
        }
        Ok(self.agent_of(thing).await?.is_some())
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

    async fn called(&self, thing: &Resource) -> Option<String> {
        let agent = self.agent_of(thing).await.ok()??.called();
        Some(say!(conversation_with_agent, agent))
    }
}
