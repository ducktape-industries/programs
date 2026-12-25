//! A Join's admission: every check `join` makes before it writes, over the rows the caller reads
//! of this network, so the op and the placed relay that lands a Join decide it alike.
use ::program::{Error, QueryCtx, already_exists, invalid, wrong_state};

use crate::light::{self, Checked};
use crate::state::{LinkRow, Trusted};
use crate::{Beginning, Door, Header, LinkId, NetworkId, Op, Opened, Relay, StateProof};

pub(crate) type Pairing = (NetworkId, LinkId, [u8; 32]);

pub(crate) struct Joining {
    pub(crate) network: NetworkId,
    pub(crate) name: String,
    pub(crate) genesis: u64,
    pub(crate) epoch_length: u64,
    pub(crate) beginning: Option<Beginning>,
    pub(crate) links: Vec<Header>,
    pub(crate) header: Header,
    pub(crate) peer: LinkId,
    pub(crate) opened: StateProof,
    pub(crate) halos: Vec<Relay>,
    pub(crate) halos_proof: StateProof,
}

impl Joining {
    pub(crate) fn of(op: Op) -> Result<Joining, Error> {
        match op {
            Op::Join {
                network,
                name,
                genesis,
                epoch_length,
                header,
                peer,
                opened,
                halos,
                halos_proof,
            } => Ok(Joining {
                network,
                name,
                genesis,
                epoch_length,
                beginning: None,
                links: Vec::new(),
                header,
                peer,
                opened,
                halos,
                halos_proof,
            }),
            Op::JoinFounded {
                network,
                name,
                genesis,
                beginning,
                links,
                header,
                peer,
                opened,
                halos,
                halos_proof,
            } => Ok(Joining {
                network,
                name,
                genesis,
                epoch_length: beginning.epoch_length,
                beginning: Some(beginning),
                links,
                header,
                peer,
                opened,
                halos,
                halos_proof,
            }),
            _ => Err(invalid("crosspond admits a Join and no other op")),
        }
    }
}

pub(crate) struct Held {
    pub(crate) door: Option<Door>,
    pub(crate) home: NetworkId,
    pub(crate) ours: [u8; 32],
}

pub(crate) struct Admitted {
    pub(crate) door: Door,
    pub(crate) row: LinkRow,
    pub(crate) relays: Vec<Relay>,
    pub(crate) pairing: Pairing,
    pub(crate) since: u64,
}

pub(crate) fn hex(id: &NetworkId) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn pinned(ctx: &QueryCtx, validators: &[Vec<u8>]) -> [u8; 32] {
    ctx.sha256(abi::encode(&validators.to_vec()))
}

pub(crate) fn named(mut relays: Vec<Relay>) -> Result<Vec<Relay>, Error> {
    let unkeyed = relays.iter().any(|relay| relay.key.len() != 32);
    if unkeyed {
        return Err(invalid("a relay's key is a 32-byte ed25519 node key"));
    }
    relays.sort_by(|one, other| one.key.cmp(&other.key));
    relays.dedup_by(|one, other| one.key == other.key);
    Ok(relays)
}

pub(crate) fn paired_already(pairing: &Pairing) -> Error {
    let (network, peer, _) = pairing;
    already_exists(format!(
        "network {} has paired its link {peer} under these keys with a link here already",
        hex(network)
    ))
}

pub(crate) fn admitted(
    ctx: &QueryCtx,
    joining: Joining,
    held: Held,
    paired: impl FnOnce(&Pairing) -> Result<bool, Error>,
) -> Result<Admitted, Error> {
    let Joining {
        network,
        name,
        genesis,
        epoch_length,
        beginning,
        links,
        header,
        peer,
        opened,
        halos,
        halos_proof,
    } = joining;
    let Some(door) = held.door else {
        return Err(wrong_state(
            "this network's door is shut: a network links here only by Open",
        ));
    };
    if epoch_length == 0 {
        return Err(invalid("an epoch is at least one block long"));
    }
    if halos.is_empty() {
        return Err(invalid(
            "a network joins naming the halos that relay it, its own Halos row",
        ));
    }
    if light::genesis(ctx, &name, genesis, beginning.as_ref()) != network {
        return Err(invalid(format!(
            "network {} is not the genesis of {name} at time {genesis}",
            hex(&network)
        )));
    }
    let first = beginning.filter(Beginning::names_validators);
    let trusted = first.map_or_else(|| header.validators.clone(), |first| first.validators);
    let validators = light::seated(&trusted)?;
    let mut row = LinkRow {
        network,
        peer: Some(peer),
        name,
        epoch_length,
        kind: header.kind,
        trusted: Trusted {
            epoch: 0,
            validators,
        },
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        closed: false,
        asked: None,
    };
    for link in &links {
        row.trusted = light::check(ctx, &row, link)?.trusted;
    }
    let Checked {
        trusted,
        header,
        time,
    } = light::check(ctx, &row, &header)?;
    let expected = Opened {
        network: held.home,
        peer: None,
        validators: held.ours,
    };
    light::opened(&header.root, peer, &expected, &opened)?;
    light::named_halos(&header.root, &halos, &halos_proof)?;
    let relays = named(halos)?;
    row.trusted = trusted;
    row.header = Some(header);
    let pairing = (row.network, peer, pinned(ctx, &row.trusted.validators));
    if paired(&pairing)? {
        return Err(paired_already(&pairing));
    }
    Ok(Admitted {
        door,
        row,
        relays,
        pairing,
        since: time,
    })
}
