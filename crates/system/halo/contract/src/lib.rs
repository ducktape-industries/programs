//! The halo program's interface: its lanes, the nodes that list themselves, the grants each one's
//! computer accepts and the slots the network places on them, as its callers speak to it.
pub use abi::role::halo::{
    Capability, Class, Code, Grants, Lane, LaneId, MAX_NAME, MAX_PAGE, Placement, PlacementId, Slot,
};

use abi::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "halo";

/// A halo listed by its own key: a peer hint, never a seat.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Node {
    pub key: Vec<u8>,
    /// The account that claimed the node: the record of who admitted the machine.
    pub owner: Option<AccountNumber>,
    /// The account the node's own Register asks to claim it.
    pub asks: Option<AccountNumber>,
    pub since: u64,
}

/// Lanes from the vote or their namespace's program; nodes by own key; slots by the placement ACL.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Lists `name` at the next free id, enabled and not pinned.
    Open {
        name: String,
        cap: Class,
    } = 0,
    /// Changes the cap and whether the lane is served; the id stays.
    /// A pinned lane refuses `enabled: false` (`invalid_input`).
    Set {
        name: String,
        cap: Class,
        enabled: bool,
    } = 1,
    /// Unlists `name`; its id is never handed out again. A pinned lane
    /// refuses it (`invalid_input`).
    Close {
        name: String,
    } = 2,
    /// Lists the signing key as a node and asks `owner` to claim it; the owner stays
    /// whoever claimed it until a Claim of the account asked.
    Register {
        owner: AccountNumber,
    } = 3,
    /// Unlists the signing key with its slots, a page of them at a time.
    Leave = 4,
    /// Removes a slot: the placement ACL, the node itself or the vote.
    Unplace {
        id: PlacementId,
    } = 6,
    Code {
        program: String,
        code: Option<Code>,
    } = 7,
    /// Signed by the account a node's Register asks: binds it as the node's owner.
    Claim {
        node: Vec<u8>,
    } = 8,
    PlaceOn {
        node: Vec<u8>,
        program: String,
        folder: Option<String>,
    } = 9,
    Placers {
        policy: Option<u64>,
    } = 10,
    Terms {
        id: PlacementId,
        terms: Option<Terms>,
    } = 11,
    Migrate {
        limit: u32,
    } = 12,
    Optional {
        program: String,
        grants: Vec<Capability>,
    } = 13,
    Grants {
        program: String,
        grants: Option<Grants>,
    } = 14,
}

/// What the placement ACL rules for one slot: the labels a want names it by, whether it takes
/// only wants naming one of them, and the accounts that may call it (anyone when none).
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Terms {
    pub labels: Vec<String>,
    pub reserved: bool,
    pub callers: Option<Vec<AccountNumber>>,
}

impl Terms {
    pub fn takes(&self, wanted: &[String], caller: Option<AccountNumber>) -> bool {
        let carried = wanted.iter().all(|label| self.labels.contains(label));
        let named_when_reserved = !self.reserved || !wanted.is_empty();
        let called = match (&self.callers, caller) {
            (None, _) => true,
            (Some(callers), Some(caller)) => callers.contains(&caller),
            (Some(_), None) => false,
        };
        carried & named_when_reserved & called
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Migrated {
    pub id: PlacementId,
    pub node: Vec<u8>,
    pub program: String,
    pub moved: Moved,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Moved {
    Same,
    Recoded { from: BlobId },
    Unplaced { why: String },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    /// Every listed lane, in id order (at most 256).
    #[ask(Reply::Lanes(Vec<Lane>))]
    Lanes,
    #[ask(Reply::Lane(Option<Lane>))]
    Lane { name: String },
    /// Nodes in key order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::Nodes { height: u64, nodes: Vec<Node>, next: Option<Vec<u8>> })]
    Nodes {
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    #[ask(Reply::Node(Option<Node>))]
    Node { key: Vec<u8> },
    /// The placements on `node` in id order after `after`.
    #[ask(Reply::Placements { height: u64, placements: Vec<Placement>, next: Option<PlacementId> })]
    Placements {
        node: Vec<u8>,
        after: Option<PlacementId>,
        limit: Option<u32>,
    },
    #[ask(Reply::Placement(Option<Placement>))]
    Placement { id: PlacementId },
    #[ask(Reply::Nodes { height: u64, nodes: Vec<Node>, next: Option<Vec<u8>> })]
    NodesOf {
        owner: AccountNumber,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    },
    #[ask(Reply::Code(Option<Code>))]
    Code { program: String },
    #[ask(Reply::Terms(Option<Terms>))]
    Terms { id: PlacementId },
    #[ask(Reply::Machine(Option<Vec<Capability>>))]
    Machine { key: Vec<u8> },
    /// Approved halo codes in key order after `after`, at most `limit` (MAX_PAGE).
    #[ask(Reply::Codes { height: u64, codes: Vec<Approved>, next: Option<String> })]
    Codes {
        after: Option<String>,
        limit: Option<u32>,
    },
    #[ask(Reply::Optional(Vec<Capability>))]
    Optional { program: String },
    #[ask(Reply::Grants(Option<Grants>))]
    Grants { program: String },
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
    Terms(Option<Terms>),
    Machine(Option<Vec<Capability>>),
    Codes {
        height: u64,
        codes: Vec<Approved>,
        next: Option<String>,
    },
    Optional(Vec<Capability>),
    Grants(Option<Grants>),
}

/// One program's approved halo code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Approved {
    pub program: String,
    pub code: Code,
}

/// The halo program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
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
    pub grants: Vec<(String, Grants)>,
}
