//! A post conversations-view hands chat to send (`conversations::frame::PostAsk`): the DM it opens
//! first, and the seal or person it posts through, as chat's room facts route it.
use view::Host;
use view::prelude::*;

use crate::{Chat, words};

pub(crate) struct Route {
    open_dm: Option<chat::Op>,
    sealer: Option<(crate::sealing::Shared, u64)>,
    direct: Option<(String, u64, u64, Option<bool>)>,
    unsigned: bool,
    slot: crate::member::Slot,
}

pub(crate) enum Sent {
    Landed,
    Held(String),
    Refused(String),
}

impl Sent {
    fn of(failed: Option<String>) -> Sent {
        match failed {
            None => Sent::Landed,
            Some(said) => Sent::Refused(said),
        }
    }
}

impl Chat {
    pub(crate) fn dm_to_open(&self, channel: &str) -> Option<chat::Op> {
        if self.info(channel).is_some() {
            return None;
        }
        let names = self.names.ready().unwrap_or(&crate::names::NO_NAMES);
        let peer = crate::names::direct_peer_of(names, self.my_account()?, channel)?;
        let name = names
            .name(&peer)
            .map(str::to_owned)
            .unwrap_or_else(|| crate::names::unnamed(&peer));
        match peer {
            chat::Principal::Account(counterpart) if chat::is_foreign(counterpart) => {
                Some(chat::Op::CreateForeignDm { counterpart, name })
            }
            chat::Principal::Account(counterpart) => {
                Some(chat::Op::CreateDmChannel { counterpart, name })
            }
            chat::Principal::Root => None,
        }
    }

    pub(crate) fn route(&mut self, channel: &str, cx: &mut Context<Self>) -> Route {
        let open_dm = self.dm_to_open(channel);
        let sealer = self.sealer(channel);
        let direct = match sealer {
            None => self.direct_peer(channel),
            Some(_) => None,
        };
        if sealer.is_some() || direct.is_some() {
            self.publish_at_press(cx);
        }
        Route {
            open_dm,
            sealer,
            direct,
            unsigned: self.seals.publication == crate::sealing::Publication::Unsupported,
            slot: self.seals.slot.clone(),
        }
    }
}

pub(crate) async fn deliver(host: &Host, route: &Route, op: conversations::Op) -> Sent {
    if let Some(open) = &route.open_dm {
        let opened = host.ask::<Submit<::chat::Chat>>(open.clone()).await;
        if let Some(said) = design::failure(&opened) {
            return Sent::Refused(format!("{} · {said}", words::OPENING_DM));
        }
    }
    if let Some((seal, me)) = &route.sealer {
        return Sent::of(crate::sealing::post(host, seal.clone(), *me, op).await);
    }
    if let Some((channel, me, peer, known)) = &route.direct {
        let person = match crate::sealing::person(host, *peer, *known).await {
            Ok(person) => person,
            Err(refusal) => return Sent::of(design::failure(&Err(refusal))),
        };
        let sealed = match person {
            true if route.unsigned => return Sent::Refused(words::CANT_SEAL_YET.to_owned()),
            true => crate::sealing::sealed_for_post(host, &route.slot, channel, *me).await,
            false => {
                let posted = host.ask::<Submit<::conversations::Conversations>>(op).await;
                return Sent::of(design::failure(&posted));
            }
        };
        return match sealed {
            Ok(seal) => Sent::of(crate::sealing::post(host, seal, *me, op).await),
            Err(crate::sealing::Unsealed::Held(said)) => Sent::Held(said.to_owned()),
            Err(crate::sealing::Unsealed::Said(said)) => Sent::Refused(said),
        };
    }
    Sent::of(design::failure(
        &host.ask::<Submit<::conversations::Conversations>>(op).await,
    ))
}
