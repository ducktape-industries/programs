//! A post conversations-view hands chat to send (`conversations_contract::frame::PostAsk`): the DM it opens
//! first, and the seal or person it posts through, as chat's room facts route it.
use std::cell::Cell;

use conversations_sealed::PeerKeys;
use view::Host;
use view::methods::refusal;
use view::prelude::*;

use crate::sealing::{Awaits, Device, Entering};
use crate::{Chat, words};

pub(crate) struct Route {
    open_dm: Option<chat_contract::Op>,
    channel: String,
    pressed: bool,
    sealer: Option<(crate::sealing::Shared, u64)>,
    direct: Option<(u64, Option<bool>)>,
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
    Held(Awaits),
    Refused(String),
}

impl Sent {
    pub(crate) fn of(failed: Option<String>) -> Sent {
        match failed {
            None => Sent::Landed,
            Some(said) => Sent::Refused(said),
        }
    }
}

impl Route {
    pub(crate) fn may_wait(&self) -> bool {
        self.sealer.is_some() || self.direct.is_some()
    }
}

impl Chat {
    pub(crate) fn dm_to_open(&self, channel: &str) -> Option<chat_contract::Op> {
        if self.info(channel).is_some() {
            return None;
        }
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

    pub(crate) fn route(&mut self, channel: &str, pressed: bool) -> Route {
        let open_dm = match pressed {
            true => self.dm_to_open(channel),
            false => None,
        };
        let sealer = self.sealer(channel);
        let direct = match sealer {
            None => self.direct(channel),
            Some(_) => None,
        };
        let entering = match pressed && (sealer.is_some() || direct.is_some()) {
            true => self.device(),
            false => None,
        };
        Route {
            open_dm,
            channel: channel.to_owned(),
            pressed,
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
    let sent = send(&host.unfelt(), route, op, enter).await;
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

async fn waits(host: &Host, route: &Route, me: u64) -> Option<Sent> {
    let (slot, channel) = (&route.slot, &route.channel);
    match crate::sealing::reach(host, slot, channel, me, route.pressed).await {
        Ok(None) => None,
        Ok(Some(afar)) => Some(match afar.keys {
            PeerKeys::Closed => Sent::Refused(words::link_closed(&afar.network)),
            PeerKeys::Refused(why) => Sent::Refused(words::keys_refused(&afar.network, &why)),
            _ => Sent::Held(Awaits::TheirNetwork(afar)),
        }),
        Err(refusal) => Some(refused(&refusal)),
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
    op: conversations_contract::Op,
    enter: impl AsyncFn() -> Option<Sent>,
) -> Sent {
    if let Err(said) = open_dm(host, route.open_dm.clone()).await {
        return Sent::Refused(said);
    }
    if let Some((seal, me)) = &route.sealer {
        if let Some(never) = crate::sealing::never_takes(&op) {
            return Sent::Refused(never);
        }
        let refused = enter().await;
        if let Some(waits) = waits(host, route, *me).await {
            return refused.unwrap_or(waits);
        }
        let sent = crate::sealing::post(host, seal.clone(), *me, op).await;
        return match (sent, refused) {
            (Sent::Landed, _) => Sent::Landed,
            (_, Some(refused)) => refused,
            (sent, None) => sent,
        };
    }
    if let Some((me, known)) = &route.direct {
        let channel = &route.channel;
        let told = match known {
            Some(sealed_only) => Ok(*sealed_only),
            None => crate::sealing::sealed_only(host, channel).await,
        };
        let sealed_only = match told {
            Ok(sealed_only) => sealed_only,
            Err(refusal) => return Sent::of(design::failure(&Err(refusal))),
        };
        if !sealed_only {
            return plain(host, route, op).await;
        }
        if let Some(never) = crate::sealing::never_takes(&op) {
            return Sent::Refused(never);
        }
        if let Some(refused) = enter().await {
            return refused;
        }
        if let Some(waits) = waits(host, route, *me).await {
            return waits;
        }
        return match crate::sealing::sealed_for_post(host, &route.slot, channel, *me).await {
            Ok(seal) => crate::sealing::post(host, seal, *me, op).await,
            Err(crate::sealing::Unsealed::Held(awaits)) => Sent::Held(awaits),
            Err(crate::sealing::Unsealed::Said(said)) => Sent::Refused(said),
        };
    }
    plain(host, route, op).await
}

async fn plain(host: &Host, route: &Route, op: conversations_contract::Op) -> Sent {
    let waited_to_be_sealed = !route.pressed;
    if waited_to_be_sealed {
        return Sent::Refused(words::NEVER_SEALED.to_owned());
    }
    let posted = host
        .ask::<Submit<::conversations_contract::Contract>>(op)
        .await;
    Sent::of(design::failure(&posted))
}
