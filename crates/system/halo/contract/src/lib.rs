//! The halo program's interface: its lanes, the nodes that list themselves and the code placed
//! on them, as its callers speak to it.
pub use abi::role::halo::{
    Capability, Class, Lane, LaneId, MAX_NAME, MAX_PAGE, Placement, PlacementId, Port, Proto,
};

use abi::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "halo";

/// A halo listed by its own key: a peer hint, never a seat.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Node {
    pub key: Vec<u8>,
    /// The account that claimed the node; placements on it are this owner's.
    pub owner: Option<AccountNumber>,
    /// The account the node's own Register asks to claim it.
    pub asks: Option<AccountNumber>,
    pub since: u64,
}

/// Lanes from the vote or their namespace's program; nodes by own key; placements by owner.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    /// Lists `name` at the next free id, enabled and not pinned.
    Open {
        name: String,
        cap: Class,
    },
    /// Changes the cap and whether the lane is served; the id stays.
    /// A pinned lane refuses `enabled: false` (`invalid_input`).
    Set {
        name: String,
        cap: Class,
        enabled: bool,
    },
    /// Unlists `name`; its id is never handed out again. A pinned lane
    /// refuses it (`invalid_input`).
    Close {
        name: String,
    },
    /// Lists the signing key as a node and asks `owner` to claim it; the owner stays
    /// whoever claimed it until a Claim of the account asked.
    Register {
        owner: AccountNumber,
    },
    /// Unlists the signing key and every placement on it.
    Leave,
    /// Places program code on a listed node with its grants: the node's owner or the vote.
    Place {
        node: Vec<u8>,
        program: String,
        code: BlobId,
        grants: Vec<Capability>,
        folder: Option<String>,
        listen: Vec<Port>,
    },
    /// Removes a placement: its node's owner, the node itself or the vote.
    Unplace {
        id: PlacementId,
    },
    Code {
        program: String,
        code: Option<Code>,
    },
    /// Signed by the account a node's Register asks: binds it as the node's owner.
    Claim {
        node: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Code {
    pub code: BlobId,
    pub len: u64,
    pub grants: Vec<Capability>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Query {
    /// Every listed lane, in id order (at most 256).
    Lanes,
    Lane {
        name: String,
    },
    /// Nodes in key order after `after`, at most `limit` (MAX_PAGE).
    Nodes {
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    Node {
        key: Vec<u8>,
    },
    /// The placements on `node` in id order after `after`.
    Placements {
        node: Vec<u8>,
        after: Option<PlacementId>,
        limit: Option<u32>,
    },
    Placement {
        id: PlacementId,
    },
    NodesOf {
        owner: AccountNumber,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    Code {
        program: String,
    },
    /// The ports a placement listens on, as its Place granted them.
    Listening {
        id: PlacementId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Lanes(Vec<Lane>),
    Lane(Option<Lane>),
    Nodes {
        height: u64,
        nodes: Vec<Node>,
        next: Option<Vec<u8>>,
    },
    Node(Option<Node>),
    Placements {
        height: u64,
        placements: Vec<Placement>,
        next: Option<PlacementId>,
    },
    Placement(Option<Placement>),
    Code(Option<Code>),
    Listening(Vec<Port>),
}

/// A lane the network is founded with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Founded {
    pub name: String,
    pub cap: Class,
    pub pinned: bool,
}

/// The founding lanes, listed in order from id 0.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Genesis {
    pub lanes: Vec<Founded>,
    pub codes: Vec<(String, Code)>,
}
