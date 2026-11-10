//! The `crosspond` program, bound to the crosspond role (`abi::role::crosspond`): links to other
//! networks, the packets this network's accounts send over them and the relay that carries them,
//! and the light client that checks each packet another network delivers before it runs.
#[cfg(feature = "light")]
#[cfg_attr(not(feature = "program"), allow(dead_code))]
mod admit;
#[cfg(feature = "light")]
#[cfg_attr(not(feature = "program"), allow(dead_code))]
mod light;
pub mod placed;
mod program;
mod queries;
#[cfg(feature = "program")]
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod tools;

pub use abi::NetworkId;
pub use abi::role::crosspond::{
    Ack, Acked, CertificateKind, Delivery, Door, Header, Holder, Link, LinkId, MAX_PAGE, Op,
    Opened, Packet, Proven, ProvenAck, ProvenLow, Query, RELAY_FRAME_ROOM, Receipt, Relay, Reply,
    Settled, StateProof, Status, Welcome, commitment_key, halos_key, low_key, max_packet,
    opened_key, relays_key, settled_key,
};
pub use abi::role::identity::AccountNumber;
pub use program::Crosspond;
pub use queries::{Links, Relays};

pub mod ask {
    use crate::{Crosspond, LinkId, PROGRAM, Query, Reply};

    #[derive(Debug)]
    pub struct Link {
        pub link: LinkId,
    }

    impl From<Link> for Query {
        fn from(asked: Link) -> Query {
            Query::Link { link: asked.link }
        }
    }

    impl ::program::Ask for Link {
        type Program = Crosspond;
        type Reply = Option<crate::Link>;
        fn answer(reply: Reply) -> Option<Option<crate::Link>> {
            match reply {
                Reply::Link(row) => Some(row),
                _ => None,
            }
        }
    }

    impl ::program::Reads for Link {
        fn touched_by(&self, program: &str, _: &[Vec<u8>]) -> bool {
            program == PROGRAM
        }
    }
}

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "crosspond";

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Founding {
    pub epoch_length: Option<u64>,
    pub links: Vec<Anchor>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Anchor {
    pub network: NetworkId,
    pub name: String,
    pub epoch_length: u64,
    pub epoch: u64,
    pub kind: CertificateKind,
    pub validators: Vec<Vec<u8>>,
    pub relays: Vec<Relay>,
    pub ports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Genesis {
    pub name: String,
    pub time: u64,
    pub epoch_length: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Changed {
    pub to: LinkId,
    pub seq: u64,
    pub status: Status,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let network = |id: &NetworkId| field("network", Value::Hash(id.to_vec()));
    let link = |id: &LinkId| field("link", Value::count(*id));
    let deadline =
        |deadline: &Option<u64>| deadline.map(|time| field("deadline", Value::Time(time)));
    let kind = |kind: &CertificateKind| field("certificate kind", Value::Text(format!("{kind:?}")));
    let (title, fields) = match op {
        Op::Open {
            network: id,
            name,
            epoch_length,
            epoch,
            kind: signing,
            validators,
            peer,
        } => (
            format!("Open a link to {name}"),
            [
                Some(network(id)),
                peer.as_ref()
                    .map(|peer| field("its link", Value::count(*peer))),
                Some(field("epoch length", Value::count(*epoch_length))),
                Some(field("epoch", Value::count(*epoch))),
                Some(kind(signing)),
                Some(field("validators", Value::count(validators.len() as u64))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Repin {
            link: id,
            epoch,
            kind: signing,
            validators,
        } => (
            "Repin the validators a link trusts".to_owned(),
            vec![
                link(id),
                field("epoch", Value::count(*epoch)),
                kind(signing),
                field("validators", Value::count(validators.len() as u64)),
            ],
        ),
        Op::Close { link: id } => ("Close a link".to_owned(), vec![link(id)]),
        Op::Hold { holder } => (
            "Hand links and ports to a holder".to_owned(),
            vec![field("holder", Value::Text(format!("{holder:?}")))],
        ),
        Op::Port { role, from } => {
            let links = from.iter().map(|id| Value::count(*id)).collect();
            let title = match from.is_empty() {
                true => format!("Close the {role} port"),
                false => format!("Open the {role} port"),
            };
            (title, vec![field("from", Value::List(links))])
        }
        Op::Send {
            to,
            port,
            op,
            deadline: until,
        } => (
            format!("Send to {port} on another network"),
            [
                Some(link(to)),
                Some(field("op", Value::bytes(op))),
                deadline(until),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::SendFor {
            to,
            port,
            op,
            deadline: until,
            account,
            told: _,
        } => (
            format!("Send to {port} on another network for account {account}"),
            [
                Some(link(to)),
                Some(field("account", Value::Account(*account))),
                Some(field("op", Value::bytes(op))),
                deadline(until),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Header { link: id, header } => (
            "Take another network's header".to_owned(),
            vec![
                link(id),
                kind(&header.kind),
                field("block", Value::bytes(&header.block)),
                field("validators", Value::count(header.validators.len() as u64)),
            ],
        ),
        Op::DeliverProven {
            link: id,
            height,
            header,
            low,
            packets,
        } => (
            format!("Deliver {} packets", packets.len()),
            [
                Some(link(id)),
                Some(field("height", Value::count(*height))),
                header
                    .as_ref()
                    .map(|header| field("header block", Value::bytes(&header.block))),
                low.as_ref()
                    .map(|low| field("acked below", Value::count(low.n))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Acked { link: id, acked } => (
            format!("Take {} acks", acked.acks.len()),
            vec![link(id), field("height", Value::count(acked.height))],
        ),
        Op::Relays { link: id, relays } => (
            "Name a link's relays".to_owned(),
            vec![link(id), field("relays", Value::count(relays.len() as u64))],
        ),
        Op::Halos { halos } => (
            "Name this network's own halos".to_owned(),
            vec![field("halos", Value::count(halos.len() as u64))],
        ),
        Op::Join {
            network: id,
            name,
            epoch_length,
            header,
            peer,
            ..
        } => (
            format!("Link {name} here on its own proof"),
            vec![
                network(id),
                field("its link", Value::count(*peer)),
                field("epoch length", Value::count(*epoch_length)),
                kind(&header.kind),
                field("validators", Value::count(header.validators.len() as u64)),
            ],
        ),
        Op::Door { door } => match door {
            Some(door) => {
                let roles = door.roles.iter().cloned().map(Value::Text).collect();
                (
                    "Open the door to networks that join on proof".to_owned(),
                    vec![field("roles", Value::List(roles))],
                )
            }
            None => ("Shut the door to joins".to_owned(), Vec::new()),
        },
        Op::Confirm { link: id, peer, .. } => (
            "Confirm a link on its other end's proof".to_owned(),
            vec![link(id), field("its link", Value::count(*peer))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);
