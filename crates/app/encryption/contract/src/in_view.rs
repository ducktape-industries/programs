//! The trait in a view: the asks go through the app, which says truthfully who sends each, and
//! [`Answering`] is what answers other programs for one that implements it.
use std::rc::Rc;

use futures::StreamExt as _;
use view::methods::{AskDevice, Capability, DeviceAsk, HostSession, WaitDevice, encode, refusal};
use view::{Answers, Asked, Host};

use crate::device::{Asks, Call, Encryption, Error, answer};
use crate::{Ask, ROLE, Resource, Sealed, TRAIT};

impl Asks for Host {
    async fn ask(&self, ask: Ask) -> Result<Vec<u8>, error::Error> {
        let sent = DeviceAsk {
            to: ROLE.to_owned(),
            body: encode(&ask),
        };
        match ask {
            Ask::Wait { .. } => Host::ask::<WaitDevice>(self, sent).await,
            Ask::Encrypt { .. } | Ask::Decrypt { .. } | Ask::Bring { .. } | Ask::Brought { .. } => {
                Host::ask::<AskDevice>(self, sent).await
            }
        }
    }
}

async fn call(host: &Host, to: &str, call: &Call) -> Result<Vec<u8>, Error> {
    let sent = DeviceAsk {
        to: to.to_owned(),
        body: encode(&(TRAIT, call)),
    };
    Ok(host.ask::<AskDevice>(sent).await?)
}

pub async fn encrypt(host: &Host, thing: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
    let to = thing.program.clone();
    answer(&call(host, &to, &Call::Encrypt { thing, plain }).await?)
}

pub async fn decrypt(host: &Host, thing: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
    let to = thing.program.clone();
    call(host, &to, &Call::Decrypt { thing, sealed }).await
}

/// What answers other programs' code for the program that `T` is of:
/// `view::export_answers!(encryption_contract::Answering<Email>)`. No other program has a text decrypted
/// before the person said yes to that one ask, but for one that `T::lets` in.
pub struct Answering<T> {
    host: Host,
    of: T,
}

impl<T: Encryption + From<Host> + 'static> Answers for Answering<T> {
    const NAME: &'static str = T::PROGRAM;
    const PACK: Option<&'static view::sentence::Pack> = T::PACK;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Blob,
        Capability::Key,
        Capability::Store,
        Capability::Device,
    ];

    fn new(host: Host) -> Self {
        Self {
            of: T::from(host.clone()),
            host,
        }
    }

    async fn answer(self: Rc<Self>, asked: Asked) -> Result<Vec<u8>, error::Error> {
        let (by, call) = asked.read::<(String, Call)>()?;
        if by != TRAIT {
            return Err(error::Error::new(
                refusal::MALFORMED_REQUEST,
                format!("{} answers {TRAIT} alone, and not {by}", T::PROGRAM),
            ));
        }
        match call {
            Call::Encrypt { thing, plain } => Ok(encode(&self.of.encrypt(thing, plain).await?)),
            Call::Decrypt { thing, sealed } => {
                if !self.may_have(&asked, &thing).await? {
                    return Err(Error::NotAllowed.into());
                }
                Ok(self.of.decrypt(thing, sealed).await?)
            }
        }
    }
}

impl<T: Encryption> Answering<T> {
    async fn may_have(&self, asked: &Asked, thing: &Resource) -> Result<bool, error::Error> {
        let is_let_in = self.of.lets(&asked.from, thing) || self.is_own(&asked.from).await?;
        if is_let_in {
            return Ok(true);
        }
        let called = self.of.called(thing).await.unwrap_or_default();
        asked.confirm(called).await
    }

    async fn is_own(&self, from: &str) -> Result<bool, error::Error> {
        let session = self.host.subscribe::<HostSession>(()).next().await;
        let session = session.transpose()?.unwrap_or_default();
        Ok(session.runs_as(T::PROGRAM) == from)
    }
}
