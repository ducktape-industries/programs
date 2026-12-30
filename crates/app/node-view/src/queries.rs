//! Typed reads of the network's computers, one row a member, each with what halo lists of that computer.
use abi::open::Open;
use futures::future::try_join_all;
use serde::{Deserialize, Serialize};
use validators_role::{Computer, WhichComputers, ask};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub key: Vec<u8>,
    pub address: Option<String>,
    pub validator: bool,
    /// The computer's keys as halo lists them: this one, and its halo's where that has its own.
    #[serde(default)]
    pub listed: Vec<Listed>,
    /// None for a validator, and where the network says nothing of it.
    #[serde(default)]
    pub seating: Option<Seating>,
}

/// One key of a computer as halo lists it: the account that owns it there, or that it asks to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub key: Vec<u8>,
    pub owner: Option<u64>,
    pub asks: Option<u64>,
}

/// How a resident stands before a vote that would seat it: why that is refused now, the last block its node said it
/// follows the network at, and the block from which its word is waited for while a vote for it is open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seating {
    pub refused: Option<String>,
    pub caught_up: Option<u64>,
    pub awaited: Option<u64>,
}

impl From<validators_role::Seating> for Seating {
    fn from(seating: validators_role::Seating) -> Self {
        Self {
            refused: seating.refused,
            caught_up: seating.caught_up,
            awaited: seating.awaited,
        }
    }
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

impl From<Computer> for Node {
    fn from(computer: Computer) -> Self {
        let seating = computer.seating.as_ref().and_then(Open::read);
        Self {
            validator: computer.validates(),
            key: computer.key,
            address: computer.address,
            listed: Vec::new(),
            seating: seating.map(Seating::from),
        }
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
            listed: Vec::new(),
            seating: None,
        }
    }
}

/// The members in the order the network names them, its validators first.
pub fn members(computers: impl IntoIterator<Item = Computer>) -> Vec<Node> {
    let members = computers.into_iter().filter(Computer::is_a_member);
    let mut nodes: Vec<Node> = members.map(Node::from).collect();
    nodes.sort_by_key(|node| !node.validator);
    nodes
}

pub(crate) async fn nodes(host: Host) -> Result<Vec<Node>, Error> {
    let of = |page| ask::Computers {
        of: WhichComputers::All,
        page,
    };
    let computers = host.query_all(of).await?;
    let nodes = members(computers.iter().filter_map(Open::read)).into_iter();
    try_join_all(nodes.map(|node| listed(&host, node))).await
}

async fn listed(host: &Host, node: Node) -> Result<Node, Error> {
    let listed = crate::hosting::listed(host, &node.key).await?;
    let listed = listed.into_iter().map(Listed::from).collect();
    Ok(Node { listed, ..node })
}
