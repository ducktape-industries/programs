//! The trait in a view: the asks go through the app, which says truthfully who sends each, and
//! [`Answering`] is what answers other programs for one that implements it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use futures::StreamExt as _;
use view::methods::{AskDevice, Capability, DeviceAsk, HostSession, WaitDevice, encode, refusal};
use view::prelude::{Context, Task};
use view::{Answers, Asked, Host};

use crate::device::{Asks, Call, Encryption, Error, Keys, answer};
use crate::{Ask, ROLE, Resource, Sealed, TRAIT};

impl Asks for Host {
    async fn ask(&self, ask: Ask) -> Result<Vec<u8>, error::Error> {
        let sent = DeviceAsk {
            to: ROLE.to_owned(),
            body: encode(&ask),
        };
        match ask {
            Ask::Wait { .. } | Ask::Comes { .. } => Host::ask::<WaitDevice>(self, sent).await,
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
    let answered = match call {
        Call::Encrypt { .. } | Call::Decrypt { .. } => host.ask::<AskDevice>(sent).await,
        Call::Comes { .. } => host.ask::<WaitDevice>(sent).await,
    };
    Ok(answered?)
}

pub async fn encrypt(host: &Host, thing: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
    let to = thing.program.clone();
    answer(&call(host, &to, &Call::Encrypt { thing, plain }).await?)
}

pub async fn decrypt(host: &Host, thing: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
    let to = thing.program.clone();
    call(host, &to, &Call::Decrypt { thing, sealed }).await
}

/// Whether what [`decrypt`] found no key for opens on this device, once that is settled ([`Ask::Comes`]).
pub async fn comes(host: &Host, thing: Resource, version: u32) -> Result<bool, Error> {
    let to = thing.program.clone();
    answer(&call(host, &to, &Call::Comes { thing, version }).await?)
}

/// The versions of things' keys that something a screen shows is under and this device lacks, each waited
/// for once. Another device of the reader's, or of somebody else who opens the thing, hands one over, which
/// no row says, so whoever waits reads again as each is here.
#[derive(Default)]
pub struct Waits(BTreeMap<(String, u32), Option<Task<()>>>);

impl Waits {
    /// Has `again` run as each of the thing's keys in `lacked` comes. One that came is asked for no more,
    /// since it opens from then on.
    pub fn wait<V: 'static>(
        &mut self,
        thing: &Resource,
        lacked: &BTreeSet<u32>,
        of: fn(&mut V) -> &mut Waits,
        again: impl Fn(&mut V, &mut Context<V>) + Clone + 'static,
        cx: &mut Context<V>,
    ) {
        let waited_before = self.0.len();
        for version in lacked.iter().copied() {
            let key = (thing.key(), version);
            if self.0.contains_key(&key) {
                continue;
            }
            let (keys, thing) = (Keys(cx.host()), thing.clone());
            let opens = async move { keys.wait_to_open(&thing, version).await };
            let (waited, again) = (key.clone(), again.clone());
            let waiting = cx.hear(opens, move |view, came, cx| match came {
                Ok(()) => {
                    of(view).0.insert(waited, None);
                    again(view, cx);
                }
                Err(why) => {
                    of(view).0.remove(&waited);
                    let (thing, version) = waited;
                    let said = format!("key {version} of {thing} did not come: {why}");
                    cx.host().log(said);
                    cx.notify();
                }
            });
            self.0.insert(key, Some(waiting));
        }
        if self.0.len() > waited_before {
            cx.notify();
        }
    }

    /// Whether a key of the thing is waited for still.
    pub fn lacks(&self, thing: &Resource) -> bool {
        let versions = (thing.key(), 0)..=(thing.key(), u32::MAX);
        self.0.range(versions).any(|(_, waiting)| waiting.is_some())
    }
}

/// What answers other programs' code for the program that `T` is of:
/// `view::export_answers!(encryption_role::Answering<Email>)`. No other program has a text decrypted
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
            Call::Comes { thing, version } => Ok(encode(&self.of.comes(thing, version).await?)),
        }
    }
}

impl<T: Encryption> Answering<T> {
    async fn may_have(&self, asked: &Asked, thing: &Resource) -> Result<bool, error::Error> {
        let is_let_in = self.of.lets(&asked.from, thing).await? || self.is_own(&asked.from).await?;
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
