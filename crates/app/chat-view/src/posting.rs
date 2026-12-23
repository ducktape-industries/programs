//! A post conversations-view hands chat to send (`conversations_contract::frame::PostAsk`): the DM it opens
//! first, and the seal or person it posts through, as chat's room facts route it.
use std::cell::Cell;

use view::Host;
use view::methods::refusal;
use view::prelude::*;

use crate::sealing::{Device, Entering};
use crate::{Chat, words};

pub(crate) struct Route {
    open_dm: Option<chat_contract::Op>,
    sealer: Option<(crate::sealing::Shared, u64)>,
    direct: Option<(String, u64, u64, Option<bool>)>,
    unsupported: bool,
    slot: crate::member::Slot,
    pub(crate) entering: Option<Device>,
}

pub(crate) struct Delivered {
    pub(crate) sent: Sent,
    pub(crate) kept: Option<(u64, Result<bool, Error>)>,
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
    pub(crate) fn dm_to_open(&self, channel: &str) -> Option<chat_contract::Op> {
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

    pub(crate) fn route(&mut self, channel: &str, pressed: bool) -> Route {
        let open_dm = self.dm_to_open(channel);
        let sealer = self.sealer(channel);
        let direct = match sealer {
            None => self.direct_peer(channel),
            Some(_) => None,
        };
        let entering = match pressed && (sealer.is_some() || direct.is_some()) {
            true => self.device(),
            false => None,
        };
        Route {
            open_dm,
            sealer,
            direct,
            unsupported: self.seals.device == Entering::Unsupported,
            slot: self.seals.slot.clone(),
            entering,
        }
    }
}

pub(crate) async fn deliver(
    host: &Host,
    route: &Route,
    op: conversations_contract::Op,
) -> Delivered {
    let kept = Cell::new(None);
    let enter = async || {
        if route.unsupported {
            return Some(Sent::Refused(words::CANT_SEAL_YET.to_owned()));
        }
        let device = route.entering.as_ref()?;
        let pass = crate::sealing::keep_account(host, device, true).await;
        let refused = pass.as_ref().err().map(refused);
        kept.set(Some((device.me(), pass)));
        refused
    };
    let sent = send(host, route, op, enter).await;
    Delivered {
        sent,
        kept: kept.into_inner(),
    }
}

fn refused(refusal: &Error) -> Sent {
    Sent::Refused(match refusal.code == refusal::UNKNOWN_REQUEST {
        true => words::CANT_SEAL_YET.to_owned(),
        false => design::sentence(refusal),
    })
}

async fn send(
    host: &Host,
    route: &Route,
    op: conversations_contract::Op,
    enter: impl AsyncFn() -> Option<Sent>,
) -> Sent {
    if let Some(open) = &route.open_dm {
        let opened = host
            .ask::<Submit<::chat_contract::Contract>>(open.clone())
            .await;
        if let Some(said) = design::failure(&opened) {
            return Sent::Refused(format!("{} · {said}", words::OPENING_DM));
        }
    }
    if let Some((seal, me)) = &route.sealer {
        let refused = enter().await;
        let failed = crate::sealing::post(host, seal.clone(), *me, op).await;
        return match (failed, refused) {
            (Some(_), Some(refused)) => refused,
            (failed, _) => Sent::of(failed),
        };
    }
    if let Some((channel, me, peer, known)) = &route.direct {
        let person = match crate::sealing::person(host, *peer, *known).await {
            Ok(person) => person,
            Err(refusal) => return Sent::of(design::failure(&Err(refusal))),
        };
        if !person {
            let posted = host
                .ask::<Submit<::conversations_contract::Contract>>(op)
                .await;
            return Sent::of(design::failure(&posted));
        }
        if let Some(refused) = enter().await {
            return refused;
        }
        return match crate::sealing::sealed_for_post(host, &route.slot, channel, *me).await {
            Ok(seal) => Sent::of(crate::sealing::post(host, seal, *me, op).await),
            Err(crate::sealing::Unsealed::Held(said)) => Sent::Held(said.to_owned()),
            Err(crate::sealing::Unsealed::Said(said)) => Sent::Refused(said),
        };
    }
    Sent::of(design::failure(
        &host
            .ask::<Submit<::conversations_contract::Contract>>(op)
            .await,
    ))
}
