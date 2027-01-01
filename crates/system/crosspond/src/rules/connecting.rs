//! A network this one connects with by its address: found by a computer of this one, proven to be the one
//! the address was made for, asked, and linked once it links back. Each step is a row, so that people
//! see how it stands and another computer goes on where one stopped.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, wrong_state};
use awaits_role::WorkEnd;
use ducklink::{Brings, Lets, NetworkLink};

use super::ends::{self, Work};
use super::{
    allowing, asking, carriage, closing, keep, links_to, next_link, open_link, open_links, standing,
};
use super::{steward, verified};
use crate::admit::{KnownBy, Proven, Proves, dialed, followed_furthest, hex, named};
use crate::connect::{asks_key, refused_key};
use crate::light;
use crate::queries::{home, newest_confirmed};
use crate::state::{ASKS, CHOSEN, CONNECTING, KNOCKS, RELAYS, WRITTEN_AT, written_now};
use crate::{
    Asks, Connecting, Coordinators, Header, LONGEST_WHY, LinkId, MOST_ASKED, NetworkId, Relay,
    Stage, StateProof,
};

/// What an address says of the network it leads to.
pub(crate) struct Address {
    pub(crate) network: NetworkId,
    pub(crate) name: String,
    relays: Vec<Relay>,
    meeting: Coordinators,
    set: [u8; 16],
}

const COPY_IT: &str = "copy the whole address from the other network's Crosspond screen";

impl Address {
    pub(crate) fn read(text: &str) -> Result<Address, Error> {
        let link = NetworkLink::read(text).map_err(|refused| invalid(refused.to_string()))?;
        let Some(brings) = link.brings else {
            return Err(invalid(format!(
                "this link names a network and nothing that finds it: {COPY_IT}"
            )));
        };
        let Brings {
            lets,
            genesis,
            set,
            introducers,
            computers,
        } = brings;
        if lets != Lets::OwnDevice {
            return Err(invalid(format!(
                "this link invites a person to that network, and whoever read it here can use it now: have its owner take it back, and {COPY_IT}"
            )));
        }
        let relays = computers.into_iter().map(|computer| Relay {
            key: computer.key,
            at: computer.at.into_iter().next().unwrap_or_default(),
        });
        let relays = dialed(named(relays.collect())?)?;
        if relays.is_empty() {
            return Err(invalid(format!(
                "this address names no computer of that network: {COPY_IT}"
            )));
        }
        Ok(Address {
            network: genesis,
            name: link.network.label,
            relays,
            meeting: Coordinators {
                sequence: 0,
                list: introducers,
            },
            set,
        })
    }
}

fn worded(roles: Vec<String>, why: String) -> Result<Asks, Error> {
    if roles.is_empty() || roles.len() > MOST_ASKED {
        return Err(invalid(format!(
            "name one to {MOST_ASKED} roles the two networks are to use, not {}",
            roles.len()
        )));
    }
    if why.len() > LONGEST_WHY {
        return Err(invalid(format!(
            "why is at most {LONGEST_WHY} bytes, not {}",
            why.len()
        )));
    }
    Ok(Asks { roles, why })
}

pub(crate) fn connect(
    ctx: &ExecCtx,
    address: &str,
    mut roles: Vec<String>,
    why: String,
) -> Result<(), Error> {
    steward(ctx)?;
    allowing::linking(ctx)?;
    let Address {
        network,
        name,
        relays,
        meeting,
        set,
    } = Address::read(address)?;
    if network == home(ctx)? {
        return Err(invalid(
            "this is this network's own address: give it to the other network, and paste theirs here",
        ));
    }
    roles.sort();
    roles.dedup();
    let asks = worded(roles, why)?;
    let mut list = allowing::allows(ctx, &network)?;
    allowing::known(ctx, &list, &asks.roles)?;
    asking::asked_in_vain(ctx, &network, &mut list)?;
    allowing::named_alone(ctx, &network, &mut list, &asks.roles)?;
    let work = Work::Connected(network);
    let newer = "the connection was asked for again";
    ends::ends(ctx, &work, WorkEnd::withdrawn(newer))?;
    if let Some(knock) = KNOCKS.get(ctx, &network)? {
        asking::let_in(ctx, network, knock, list)?;
        return ends::at_once(ctx);
    }
    if newest_confirmed(ctx, network)?.is_some() {
        allowing::changed(ctx, network, list)?;
        return ends::at_once(ctx);
    }
    ASKS.put(ctx, &network, &asks);
    written_now(ctx, asks_key(&network));
    CHOSEN.insert(ctx, &network);
    allowing::changed(ctx, network, list)?;
    let half = open_links(ctx, network)?.into_iter().next_back();
    let stage = match half {
        Some(link) => {
            RELAYS.put(ctx, &link, &relays);
            Stage::Asking { link }
        }
        None => Stage::Finding,
    };
    let before = CONNECTING.get(ctx, &network)?;
    let connecting = Connecting {
        name,
        relays,
        meeting,
        set,
        attempt: before.map_or(1, |before| before.attempt.saturating_add(1)),
        since: ctx.env().height,
        stage,
    };
    CONNECTING.put(ctx, &network, &connecting);
    ends::starts(ctx, &work)
}

fn connecting(ctx: &QueryCtx, network: &NetworkId) -> Result<Connecting, Error> {
    CONNECTING.get(ctx, network)?.ok_or_else(|| {
        not_found(format!(
            "this network connects with no {} now: ConnectWith begins it",
            hex(network)
        ))
    })
}

pub(crate) fn look_again(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    allowing::linking(ctx)?;
    let held = connecting(ctx, &network)?;
    match held.stage {
        Stage::Finding | Stage::Unreached { .. } => {}
        Stage::Asking { .. } => {
            return Err(wrong_state(format!(
                "{} was found before: Connection says how it stands",
                held.name
            )));
        }
        Stage::Declined => {
            return Err(wrong_state(format!(
                "{}'s people said no, and their network hears no more of this one until they connect with it themselves",
                held.name
            )));
        }
    }
    let connecting = Connecting {
        attempt: held.attempt.saturating_add(1),
        since: ctx.env().height,
        stage: Stage::Finding,
        ..held
    };
    CONNECTING.put(ctx, &network, &connecting);
    Ok(())
}

pub(crate) fn founded(ctx: &ExecCtx, proves: Proves) -> Result<(), Error> {
    carriage::our_halo(ctx)?;
    allowing::linking(ctx)?;
    let network = proves.network;
    let held = connecting(ctx, &network)?;
    if !matches!(held.stage, Stage::Finding | Stage::Unreached { .. }) {
        return Err(wrong_state(format!(
            "{} was found before: Connection says how it stands",
            held.name
        )));
    }
    let links = links_to(ctx, network)?;
    let known = followed_furthest(&links).map_or(KnownBy::Address(&held.set), KnownBy::Link);
    let Proven {
        row, relays, since, ..
    } = proves.checked(ctx, known)?;
    let link = next_link(ctx)?;
    keep(ctx, link, &row, since)?;
    RELAYS.put(ctx, &link, &relays);
    if !held.meeting.list.is_empty() {
        standing::met(ctx, link, held.meeting.clone())?;
    }
    let connecting = Connecting {
        name: row.name,
        stage: Stage::Asking { link },
        ..held
    };
    CONNECTING.put(ctx, &network, &connecting);
    ctx.set_return_data(abi::encode(&link));
    Ok(())
}

pub(crate) fn unreached(
    ctx: &ExecCtx,
    network: NetworkId,
    attempt: u64,
    why: String,
) -> Result<(), Error> {
    carriage::our_halo(ctx)?;
    let held = connecting(ctx, &network)?;
    let is_newest = held.attempt == attempt && held.stage == Stage::Finding;
    if !is_newest {
        return Err(wrong_state(
            "a newer try is under way, or the network was found",
        ));
    }
    if why.len() > LONGEST_WHY {
        return Err(invalid(format!("why is at most {LONGEST_WHY} bytes")));
    }
    let failed = WorkEnd::failed(why.clone());
    let connecting = Connecting {
        stage: Stage::Unreached { why },
        ..held
    };
    CONNECTING.put(ctx, &network, &connecting);
    ends::ends(ctx, &Work::Connected(network), failed)
}

/// The network a half link leads to proves that it keeps this one out.
pub(crate) fn declined(
    ctx: &ExecCtx,
    id: LinkId,
    header: &Header,
    refused: &[u8],
    proof: &StateProof,
) -> Result<(), Error> {
    let row = open_link(ctx, id)?;
    if row.peer.is_some() {
        return Err(wrong_state(format!(
            "link {id} to {} is confirmed: that it closed there is told by its closed row",
            row.name
        )));
    }
    let checked = verified(ctx, id, &row, header)?;
    let key = refused_key(&home(ctx)?);
    let says = "that the other network keeps this one out";
    light::held(&checked.header.root, &key, refused, proof, says)?;
    let (network, name) = (row.network, row.name.clone());
    closing::shut(ctx, id, row)?;
    closing::tells_no_more(ctx, id)?;
    if let Some(held) = CONNECTING.get(ctx, &network)? {
        let connecting = Connecting {
            stage: Stage::Declined,
            ..held
        };
        CONNECTING.put(ctx, &network, &connecting);
        asked_no_more(ctx, &network);
    }
    let failed = WorkEnd::failed(format!("{name}'s people said no"));
    ends::ends(ctx, &Work::Connected(network), failed)
}

fn asked_no_more(ctx: &ExecCtx, network: &NetworkId) {
    ASKS.remove(ctx, network);
    WRITTEN_AT.remove(ctx, &asks_key(network));
}

/// A link to the network has its other end.
pub(super) fn confirmed(ctx: &ExecCtx, network: NetworkId, name: &str) -> Result<(), Error> {
    CONNECTING.remove(ctx, &network);
    asked_no_more(ctx, &network);
    let done = WorkEnd::done(format!("this network and {name} are connected"));
    ends::ends(ctx, &Work::Connected(network), done)
}

pub(super) fn give_up(ctx: &ExecCtx, network: NetworkId, why: &str) -> Result<(), Error> {
    if !CONNECTING.has(ctx, &network) {
        return Ok(());
    }
    CONNECTING.remove(ctx, &network);
    asked_no_more(ctx, &network);
    ends::ends(ctx, &Work::Connected(network), WorkEnd::failed(why))
}

pub(super) fn forget(ctx: &ExecCtx, why: &str) -> Result<(), Error> {
    for (network, _) in CONNECTING.all(ctx)? {
        give_up(ctx, network, why)?;
    }
    Ok(())
}

/// This network's own address: its link, which lets nobody in, with the computers that carry its links
/// and what its validators go by. None while no computer does.
pub(crate) fn address(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    use crate::state::{GENESIS, HALOS, LinkRow, MEETING, Trusted};
    let halos = HALOS.get(ctx)?.unwrap_or_default();
    let genesis = GENESIS.get(ctx)?;
    let Some((name, epoch_length)) =
        genesis.and_then(|genesis| Some((genesis.name, genesis.epoch_length?)))
    else {
        return Ok(None);
    };
    if halos.is_empty() {
        return Ok(None);
    }
    let home = home(ctx)?;
    let now = LinkRow {
        network: home,
        peer: None,
        name: name.clone(),
        epoch_length,
        kind: crate::CertificateKind::Ed25519SimplexFinalize,
        trusted: Trusted {
            epoch: 0,
            validators: super::seated(ctx)?,
        },
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        closed: false,
        asked: None,
    };
    let network = ducklink::ChainId::of(&name, &home)
        .ok_or_else(|| wrong_state(format!("the network's name {name:?} is no chain label")))?;
    let introducers = MEETING
        .get(ctx)?
        .map(|meeting| meeting.list)
        .unwrap_or_default();
    let computers = halos.into_iter().map(|halo| ducklink::Computer {
        key: halo.key,
        at: Some(halo.at)
            .filter(|at| !at.is_empty())
            .into_iter()
            .collect(),
    });
    let brings = Brings {
        lets: Lets::OwnDevice,
        genesis: home,
        set: light::goes_by(ctx, &now),
        introducers,
        computers: computers.collect(),
    };
    let link = NetworkLink {
        network,
        brings: Some(brings),
    };
    Ok(Some(link.to_string()))
}
