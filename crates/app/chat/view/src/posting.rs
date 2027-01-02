//! A post the framed conversation hands chat to seal (`conversation::frame::PostAsk`): the DM it opens
//! first, and the seal or person it posts through, as chat's room facts route it. What goes out in the
//! clear is the frame's own to send.
use chat_sealed::{Awaits, Ended, Through, Unsent, talk};
use conversations_sealed::Post;
use encryption_role::device::Keys;
use view::Host;
use view::methods::refusal;
use view::prelude::*;

use crate::member::InApp;
use crate::sealing::{Device, Entering};
use crate::{Chat, words};

pub(crate) struct Route {
    open_dm: Option<chat_contract::Op>,
    /// None where the place was read as one that takes posts unsealed.
    sealed: Option<chat_sealed::Route<InApp>>,
    unsupported: bool,
    pub(crate) entering: Option<Device>,
}

pub(crate) struct Delivered {
    pub(crate) sent: Sent,
    pub(crate) kept: Option<(u64, Result<Ended, Error>)>,
}

pub(crate) enum Sent {
    Landed,
    Held(Awaits),
    Refused(String),
    /// It is said in the clear, which the frame that asked does itself.
    InTheClear,
}

impl Route {
    pub(crate) fn may_wait(&self) -> bool {
        self.sealed.is_some()
    }
}

impl Chat {
    pub(crate) fn dm_to_open(&self, channel: &str) -> Option<chat_contract::Op> {
        match self.info(channel) {
            Some(_) => None,
            None => self.op_to_open(channel),
        }
    }

    /// What opens a direct room. Of one that stands it changes nothing, but has chat make the key that
    /// what is said there with an agent goes under, where nobody did yet.
    pub(crate) fn op_to_open(&self, channel: &str) -> Option<chat_contract::Op> {
        let names = self.names();
        let peer = crate::names::direct_peer_of(names, self.my_account()?, channel)?;
        let name = names
            .name(&peer)
            .map(str::to_owned)
            .unwrap_or_else(|| crate::names::handle(&peer));
        match peer {
            chat_contract::Principal::Account(counterpart)
                if chat_contract::is_foreign(counterpart) =>
            {
                Some(chat_contract::Op::CreateForeignDm { counterpart, name })
            }
            chat_contract::Principal::Account(counterpart) => {
                Some(chat_contract::Op::CreateDmChannel { counterpart, name })
            }
            chat_contract::Principal::Root => None,
        }
    }

    /// The way a post to `channel` goes; none while chat hasn't read whether the place is sealed.
    pub(crate) fn route(&self, channel: &str, pressed: bool) -> Option<Route> {
        let through = match (self.sealer(channel), self.direct(channel)) {
            (Some((seal, me)), _) => Some((me, Through::Seal(seal))),
            (None, Some((me, sealed_only))) => Some((me, Through::Direct { sealed_only })),
            (None, None) if self.read_open(channel) => None,
            (None, None) => return None,
        };
        let open_dm = match pressed {
            true => self.dm_to_open(channel),
            false => None,
        };
        let entering = match pressed && through.is_some() {
            true => self.device(),
            false => None,
        };
        Some(Route {
            open_dm,
            sealed: through.map(|(me, through)| chat_sealed::Route {
                slot: self.seals.slot.clone(),
                channel: channel.to_owned(),
                me,
                pressed,
                through,
            }),
            unsupported: self.seals.device == Entering::Unsupported,
            entering,
        })
    }
}

/// Sends `post`, which goes sealed or not at all where it is `only_sealed`.
pub(crate) async fn deliver(
    host: &Host,
    route: &Route,
    post: Post,
    only_sealed: bool,
) -> Delivered {
    let mut kept = None;
    let enter = async || {
        if route.unsupported {
            return Err(Error::new(refusal::UNKNOWN_REQUEST, words::CANT_SEAL_YET));
        }
        let Some(device) = &route.entering else {
            return Ok(());
        };
        let pass = crate::sealing::keep_account(host, device, true).await;
        kept = Some((device.me(), pass.clone()));
        pass.map(|_| ())
    };
    let sent = match send(&host.unfelt(), route, post, enter).await {
        Sent::InTheClear if only_sealed => Sent::Refused(words::NEVER_SEALED.to_owned()),
        sent => sent,
    };
    Delivered { sent, kept }
}

fn why(unsent: Unsent) -> String {
    match unsent {
        Unsent::LinkClosed { network } => words::link_closed(&network),
        Unsent::KeysRefused { network, why } => words::keys_refused(&network, &why),
        Unsent::TakesNoThreads => words::TALK_NO_THREADS.to_owned(),
        Unsent::StillPending => words::SEAL_PENDING.to_owned(),
        Unsent::Entering(refused) => match refused.code == refusal::UNKNOWN_REQUEST {
            true => words::CANT_SEAL_YET.to_owned(),
            false => design::sentence(&refused),
        },
        Unsent::Refused(refused) => crate::sealing::said(refused).unwrap_or_default(),
    }
}

pub(crate) async fn open_dm(host: &Host, open: Option<chat_contract::Op>) -> Result<(), String> {
    let Some(open) = open else {
        return Ok(());
    };
    let opened = host.ask::<Submit<::chat_contract::Contract>>(open).await;
    match design::failure(&opened) {
        None => Ok(()),
        Some(said) => Err(format!("{} · {said}", words::OPENING_DM)),
    }
}

async fn send(
    host: &Host,
    route: &Route,
    post: Post,
    enter: impl AsyncFnOnce() -> Result<(), Error>,
) -> Sent {
    if let Err(said) = open_dm(host, route.open_dm.clone()).await {
        return Sent::Refused(said);
    }
    let Some(sealed) = &route.sealed else {
        return plain(&post);
    };
    let sent = match chat_sealed::send(host, sealed, post, enter).await {
        chat_sealed::Sent::Unsealed(post) => match talk::with(&sealed.channel, sealed.me) {
            Some(with) => {
                talk::send::<InApp, _>(host, &Keys(host.clone()), (&with, sealed.me), post).await
            }
            None => chat_sealed::Sent::Unsealed(post),
        },
        sent => sent,
    };
    match sent {
        chat_sealed::Sent::Landed => Sent::Landed,
        chat_sealed::Sent::Held(awaits) => Sent::Held(awaits),
        chat_sealed::Sent::Unsent(unsent) => Sent::Refused(why(unsent)),
        chat_sealed::Sent::Unknown(error) => Sent::Refused(why(Unsent::Refused(error))),
        chat_sealed::Sent::Unsealed(post) => plain(&post),
    }
}

fn plain(post: &Post) -> Sent {
    match post.files.is_empty() {
        true => Sent::InTheClear,
        false => Sent::Refused(words::NEVER_SEALED.to_owned()),
    }
}
