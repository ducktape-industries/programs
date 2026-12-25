//! Typed reads of valset, folded into one row per key; and the votes that wait, with whose voices a key
//! casts.
use serde::{Deserialize, Serialize};
use valset_contract::{Membership, Motion, PageRequest, Role, ask};
use view::prelude::*;
use vote_view::Waits;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub key: Vec<u8>,
    pub address: Option<String>,
    pub validator: bool,
    pub seat: Option<u32>,
}

impl Node {
    /// Its address, or the dash where valset holds none.
    pub fn shown_address(&self) -> &str {
        self.address.as_deref().unwrap_or(crate::words::NO_VALUE)
    }
}

/// The consensus keys and the memberships, as one list: validators in seat
/// order, then residents in the order valset keeps them. Each key once.
pub fn fold(validators: &[Vec<u8>], members: Vec<Membership>) -> Vec<Node> {
    let seat = |key: &[u8]| {
        validators
            .iter()
            .position(|seated| seated == key)
            .map(|at| at as u32)
    };
    let mut nodes: Vec<Node> = Vec::with_capacity(members.len());
    for member in members {
        if nodes.iter().any(|node| node.key == member.key) {
            continue;
        }
        nodes.push(Node {
            seat: seat(&member.key),
            validator: member.role == Role::Validator,
            key: member.key,
            address: member.address,
        });
    }
    for key in validators {
        if !nodes.iter().any(|node| &node.key == key) {
            nodes.push(Node {
                key: key.clone(),
                address: None,
                validator: true,
                seat: seat(key),
            });
        }
    }
    nodes.sort_by_key(|node| (!node.validator, node.seat.unwrap_or(u32::MAX)));
    nodes
}

pub(crate) async fn nodes(host: Host) -> Result<Vec<Node>, Error> {
    let validators = host.query(ask::Validators).await?;
    let members = host
        .query_all(|after| ask::Memberships {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    Ok(fold(&validators, members))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Motions {
    pub(crate) needed: u64,
    pub(crate) waiting: Vec<Waiting>,
    /// what a vote is cast beside
    pub(crate) waits: Waits,
}

impl Motions {
    pub(crate) fn voters(&self, motion: &Motion) -> &[Vec<u8>] {
        let row = |row: &&Waiting| row.motion.as_ref() == Some(motion);
        let row = self.waiting.iter().find(row);
        row.map_or(&[], |row| row.voters.as_slice())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) motion: Option<Motion>,
    pub(crate) voters: Vec<Vec<u8>>,
}

pub(crate) async fn voices(host: Host, key: Vec<u8>) -> Result<Vec<Vec<u8>>, Error> {
    host.query(ask::Voices { key }).await
}

pub(crate) async fn motions(host: Host) -> Result<Motions, Error> {
    let mut waiting = Vec::new();
    let mut after = None;
    let mut read_at = u64::MAX;
    let needed = loop {
        let list = PageRequest {
            after,
            ..PageRequest::every()
        };
        let (needed, page) = host.query(ask::Waiting { page: list }).await?;
        read_at = read_at.min(page.height);
        let rows = page.items.iter().filter_map(|row| row.read());
        waiting.extend(rows.map(|row| Waiting {
            motion: row.motion.read(),
            voters: row.voters,
        }));
        after = page.next;
        if after.is_none() {
            break needed;
        }
    };
    let motions = waiting.iter().filter_map(|row| row.motion.clone());
    let waits = Waits::read(&host, read_at, motions.collect()).await;
    Ok(Motions {
        needed,
        waits,
        waiting,
    })
}
