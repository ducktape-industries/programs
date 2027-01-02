//! The conversation's program answers for its keys on this device. Its reader is the person in the
//! conversation; only that program can identify the conversation and its other peer.
use encryption_role::device::{Call, Encryption, Error, Keys};
use encryption_role::{Answering, Named, Resource, Sealed, TRAIT};
use futures::StreamExt as _;
use identity_role::{Known, Nature, Reference, ask};
use std::marker::PhantomData;
use std::rc::Rc;
use view::methods::Capability;
use view::prelude::{Error as Refused, Host, HostSession};
use view::{Answers, Asked};

/// A program that keeps such conversations, on its reader's device.
pub trait Talks: 'static {
    const PROGRAM: &'static str;
    const PACK: Option<&'static view::sentence::Pack>;
    fn conversation_with_agent(agent: String) -> String;

    /// The agent the reader talks with in the conversation at `place`; None for
    /// anything else.
    fn agent_in(
        host: &Host,
        place: &Resource,
        person: u64,
    ) -> impl Future<Output = Result<Option<u64>, Refused>>;
}

struct TalkKeys<T>(Host, PhantomData<T>);

impl<T> From<Host> for TalkKeys<T> {
    fn from(host: Host) -> Self {
        Self(host, PhantomData)
    }
}

impl<T> TalkKeys<T> {
    fn keys(&self) -> Keys<Host> {
        Keys(self.0.clone())
    }
}

impl<T: Talks> Encryption for TalkKeys<T> {
    const PROGRAM: &'static str = T::PROGRAM;
    const PACK: Option<&'static view::sentence::Pack> = T::PACK;

    async fn encrypt(&self, thing: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
        self.keys().encrypt(&thing, plain).await
    }

    async fn decrypt(&self, thing: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
        self.keys().decrypt(&thing, sealed).await
    }

    async fn called(&self, thing: &Resource) -> Option<String> {
        let agent = self.agent_of(thing).await.ok()??.called();
        Some(T::conversation_with_agent(agent))
    }
}

impl<T: Talks> TalkKeys<T> {
    async fn agent_of(&self, thing: &Resource) -> Result<Option<Known>, Error> {
        let session = self.0.subscribe::<HostSession>(()).next().await;
        let session = session.transpose()?.unwrap_or_default();
        let Some(person) = session.account else {
            return Ok(None);
        };
        if session.runs_as(T::PROGRAM) != thing.program {
            return Ok(None);
        }
        let place = Named::of(thing).thing;
        let Some(agent) = T::agent_in(&self.0, &place, person).await? else {
            return Ok(None);
        };
        let are = vec![Reference::Account(agent)];
        let known = self.0.query(ask::Who { are }).await?.into_iter();
        let mut known = known.flatten().filter_map(|known| known.read());
        Ok(known.find(|known| matches!(known.nature(), Some(Nature::Agent { .. }))))
    }
}

/// Only the model provider can open an agent conversation without asking the person.
/// Requests from other programs go through the ordinary confirmation on this device.
pub struct TalkAnswers<T: Talks> {
    keys: TalkKeys<T>,
    of_anyone: Rc<Answering<TalkKeys<T>>>,
}

impl<T: Talks> Answers for TalkAnswers<T> {
    const NAME: &'static str = <Answering<TalkKeys<T>> as Answers>::NAME;
    const PACK: Option<&'static view::sentence::Pack> = <Answering<TalkKeys<T>> as Answers>::PACK;
    const CAPABILITIES: &'static [Capability] = <Answering<TalkKeys<T>> as Answers>::CAPABILITIES;

    fn new(host: Host) -> Self {
        Self {
            keys: TalkKeys::from(host.clone()),
            of_anyone: Rc::new(Answering::new(host)),
        }
    }

    async fn answer(self: Rc<Self>, asked: Asked) -> Result<Vec<u8>, view::host::Error> {
        let (by, call) = asked.read::<(String, Call)>()?;
        if let Call::Decrypt { thing, sealed } = call
            && by == TRAIT
        {
            let host = &self.keys.0;
            let model = host.seated(harness_provider_trait::NAME).await?;
            if model.as_deref() == Some(asked.from.as_str())
                && self.keys.agent_of(&thing).await?.is_some()
            {
                return Ok(self.keys.decrypt(thing, sealed).await?);
            }
        }
        self.of_anyone.clone().answer(asked).await
    }
}
