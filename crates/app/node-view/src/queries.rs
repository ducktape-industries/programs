//! Typed reads of valset, folded into one row per key, each with what halo lists of that computer; and the
//! votes that wait, with whose voices a key casts.
use futures::future::try_join_all;
use serde::{Deserialize, Serialize};
use valset_contract::{Candidates, Membership, Motion, PageRequest, Role, Seating, ask};
use view::prelude::*;
use vote_view::Waits;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub key: Vec<u8>,
    pub address: Option<String>,
    pub validator: bool,
    pub seat: Option<u32>,
    /// The computer's keys as halo lists them: this one, and its halo's where that has its own.
    #[serde(default)]
    pub listed: Vec<Listed>,
}

/// One key of a computer as halo lists it: the account that owns it there, or that it asks to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub key: Vec<u8>,
    pub owner: Option<u64>,
    pub asks: Option<u64>,
}

impl From<halo_contract::Node> for Listed {
    fn from(node: halo_contract::Node) -> Self {
        Self {
            key: node.key,
            owner: node.owner,
            asks: node.asks,
        }
    }
}

impl Listed {
    pub fn is_of(&self, account: u64) -> bool {
        self.owner.or(self.asks) == Some(account)
    }
}

impl Node {
    /// Whether `key` is one of this computer's, its node's or its halo's.
    pub fn is(&self, key: &[u8]) -> bool {
        self.key == key || self.listed.iter().any(|one| one.key == key)
    }

    pub fn outside(key: Vec<u8>) -> Self {
        Self {
            key,
            address: None,
            validator: false,
            seat: None,
            listed: Vec::new(),
        }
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
            listed: Vec::new(),
        });
    }
    for key in validators {
        if !nodes.iter().any(|node| &node.key == key) {
            nodes.push(Node {
                key: key.clone(),
                address: None,
                validator: true,
                seat: seat(key),
                listed: Vec::new(),
            });
        }
    }
    nodes.sort_by_key(|node| (!node.validator, node.seat.unwrap_or(u32::MAX)));
    nodes
}

pub(crate) async fn nodes(host: Host) -> Result<Vec<Node>, Error> {
    let members = host.query_all(|page| ask::Memberships { page });
    let (validators, members) = futures::try_join!(host.query(ask::Validators), members)?;
    let nodes = fold(&validators, members).into_iter();
    try_join_all(nodes.map(|node| listed(&host, node))).await
}

async fn listed(host: &Host, node: Node) -> Result<Node, Error> {
    let listed = hosting_view::listed(host, &node.key).await?;
    let listed = listed.into_iter().map(Listed::from).collect();
    Ok(Node { listed, ..node })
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

    /// Whether the votes for it are in. A promotion then waits for the word of the computer it seats.
    pub(crate) fn has_its_votes(&self, motion: &Motion) -> bool {
        self.voters(motion).len() as u64 >= self.needed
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

/// None for a key that is a validator already or no member, and where valset is from before it told.
pub(crate) async fn seating(host: Host, key: Vec<u8>) -> Result<Option<Seating>, Error> {
    let told = vote_view::known(host.query(ask::Seating { key }).await)?;
    Ok(told.flatten().and_then(|told| told.read()))
}

pub(crate) async fn candidates(host: Host) -> Result<Option<Candidates>, Error> {
    let told = vote_view::known(host.query(ask::Candidates).await)?;
    Ok(told.and_then(|told| told.read()))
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
