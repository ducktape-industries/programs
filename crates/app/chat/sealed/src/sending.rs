//! A post sent to a room that seals, in the order every client keeps: this device enters its account,
//! the other network answers for its keys where the room has one, and the post goes sealed.
use std::cell::RefCell;
use std::rc::Rc;

use conversations_sealed::{Afar, Client, PeerKeys, Post, Posted, Sent as Outcome};
use error::Error;
use mls_view::ready;

use crate::{Holder, Read, Rooms, Shared, Slot, read_room, seal_room, sealed_only};

/// What a post waits for until its room can be sealed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Awaits {
    ThisDevice,
    TheirDevice,
    TheirNetwork(Afar),
    /// The key of the room with an agent, that its person's devices make: the first one, or the one
    /// that follows `after`. `is_made` where chat had one made, which it does as the room opens.
    Key {
        after: Option<u32>,
        is_made: bool,
    },
}

impl Awaits {
    fn of(afar: Option<&Afar>) -> Awaits {
        afar.map_or(Awaits::TheirDevice, |afar| {
            Awaits::TheirNetwork(afar.clone())
        })
    }
}

/// Why a post did not go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsent {
    LinkClosed {
        network: String,
    },
    KeysRefused {
        network: String,
        why: String,
    },
    /// A room with an agent is one talk, without threads.
    TakesNoThreads,
    /// The room was sealed and no read shows it yet.
    StillPending,
    /// This device could not enter its account, or not reach the other network.
    Entering(Error),
    Refused(Error),
}

/// How a post ended.
pub enum Sent {
    Landed,
    /// It went out and no answer says whether a block carried it, so it may stand in the room.
    Unknown(Error),
    Held(Awaits),
    Unsent(Unsent),
    /// The room takes posts unsealed, so nothing was sent: the post comes back.
    Unsealed(Post),
}

/// What the sender knows of the room: its seal, or a direct room not sealed yet, with whether it
/// takes sealed posts alone where that was read.
pub enum Through<S: Holder> {
    Seal(Shared<S>),
    Direct { sealed_only: Option<bool> },
}

/// Where a post goes; `pressed` when a person sends it now, not a client taking up one that waited.
pub struct Route<S: Holder> {
    pub slot: Slot<S>,
    pub channel: String,
    pub me: u64,
    pub pressed: bool,
    pub through: Through<S>,
}

/// Sends `post`, with `enter` run where this device must be in its account first.
pub async fn send<S: Holder>(
    host: &S::Host,
    route: &Route<S>,
    post: Post,
    enter: impl AsyncFnOnce() -> Result<(), Error>,
) -> Sent {
    match &route.through {
        Through::Seal(seal) => send_in(host, route, seal, post, enter).await,
        Through::Direct { sealed_only } => {
            send_direct(host, route, *sealed_only, post, enter).await
        }
    }
}

async fn send_in<S: Holder>(
    host: &S::Host,
    route: &Route<S>,
    seal: &Shared<S>,
    post: Post,
    enter: impl AsyncFnOnce() -> Result<(), Error>,
) -> Sent {
    let refused = enter().await.err().map(Unsent::Entering);
    let sent = match waits(host, route).await {
        Some(waits) => waits,
        None => post_in(host, seal, post).await,
    };
    match (sent, refused) {
        (sent @ (Sent::Landed | Sent::Unknown(_)), _) | (sent, None) => sent,
        (_, Some(refused)) => Sent::Unsent(refused),
    }
}

async fn send_direct<S: Holder>(
    host: &S::Host,
    route: &Route<S>,
    known: Option<bool>,
    post: Post,
    enter: impl AsyncFnOnce() -> Result<(), Error>,
) -> Sent {
    let told = match known {
        Some(sealed_only) => Ok(sealed_only),
        None => sealed_only(host, &route.channel).await,
    };
    match told {
        Ok(true) => {}
        Ok(false) => return Sent::Unsealed(post),
        Err(refusal) => return Sent::Unsent(Unsent::Refused(refusal)),
    }
    if let Err(refusal) = enter().await {
        return Sent::Unsent(Unsent::Entering(refusal));
    }
    match seal_for(host, route).await {
        Ok(seal) => post_in(host, &seal, post).await,
        Err(unsent) => unsent,
    }
}

/// The room's seal for a post along `route`, begun where a direct room that takes sealed posts alone
/// has none yet, or why no post goes: read first by whoever puts a post's files on the network.
pub async fn seal_for<S: Holder>(host: &S::Host, route: &Route<S>) -> Result<Shared<S>, Sent> {
    match waits(host, route).await {
        Some(waits) => Err(waits),
        None => sealed_for_post(host, route).await,
    }
}

async fn waits<S: Holder>(host: &S::Host, route: &Route<S>) -> Option<Sent> {
    let reached = match Rooms::<S>::between_networks(&route.channel) {
        true => reach(host, route).await,
        false => Ok(None),
    };
    let afar = match reached {
        Ok(None) => return None,
        Ok(Some(afar)) => afar,
        Err(refusal) => return Some(Sent::Unsent(Unsent::Entering(refusal))),
    };
    let network = afar.network.clone();
    Some(match &afar.keys {
        PeerKeys::Closed => Sent::Unsent(Unsent::LinkClosed { network }),
        PeerKeys::Refused(why) => Sent::Unsent(Unsent::KeysRefused {
            network,
            why: why.clone(),
        }),
        _ => Sent::Held(Awaits::TheirNetwork(afar)),
    })
}

async fn reach<S: Holder>(host: &S::Host, route: &Route<S>) -> Result<Option<Afar>, Error> {
    let held = ready(host, &route.slot, route.me).await?;
    conversations_sealed::reach::<Rooms<S>>(host, &held, &route.channel, route.pressed).await
}

async fn sealed_for_post<S: Holder>(host: &S::Host, route: &Route<S>) -> Result<Shared<S>, Sent> {
    let (slot, channel, me) = (&route.slot, &route.channel, route.me);
    let refused = |refusal: Error| Sent::Unsent(Unsent::Refused(refusal));
    let (sealable, peer_live, direct) = match read_room(host, slot, channel, me).await {
        Ok(Read::Sealed(seal)) => return Ok(Rc::new(RefCell::new(seal))),
        Ok(Read::Open {
            sealable,
            peer_live,
            direct,
            ..
        }) => (sealable, peer_live, direct),
        Err(refusal) => return Err(refused(refusal)),
    };
    let sealed = match (peer_live, sealable) {
        (false, _) => {
            let afar = direct.and_then(|direct| direct.afar);
            return Err(Sent::Held(Awaits::of(afar.as_ref())));
        }
        (true, false) => return Err(Sent::Held(Awaits::ThisDevice)),
        (true, true) => seal_room(host, slot, channel, me).await,
    };
    match (read_room(host, slot, channel, me).await, sealed) {
        (Ok(Read::Sealed(seal)), _) => Ok(Rc::new(RefCell::new(seal))),
        (Ok(Read::Open { .. }), Err(refusal)) | (Err(refusal), _) => Err(refused(refusal)),
        (Ok(Read::Open { .. }), Ok(())) => Err(Sent::Unsent(Unsent::StillPending)),
    }
}

async fn post_in<S: Holder>(host: &S::Host, seal: &Shared<S>, post: Post) -> Sent {
    let (slot, channel, me, may_owe) = {
        let seal = seal.borrow();
        let may_owe = seal.dues().is_none_or(|dues| dues.owed) || !seal.standing.within;
        (seal.slot.clone(), seal.channel.clone(), seal.me, may_owe)
    };
    let posted = async {
        let held = ready(host, &slot, me).await?;
        let posted = conversations_sealed::post::<Rooms<S>>(host, &held, &channel, may_owe, post);
        Ok(match posted.await? {
            Posted::Sent(Outcome::Taken) => Sent::Landed,
            Posted::Sent(Outcome::Unknown(error)) => Sent::Unknown(error),
            Posted::Sent(Outcome::Refused(refusal)) => return Err(refusal),
            Posted::Unseated => {
                let afar = conversations_sealed::peer::<Rooms<S>>(host, &held, &channel).await?;
                Sent::Held(Awaits::of(afar.as_ref()))
            }
        })
    };
    let refused = |refusal: Error| Sent::Unsent(Unsent::Refused(refusal));
    posted.await.unwrap_or_else(refused)
}
