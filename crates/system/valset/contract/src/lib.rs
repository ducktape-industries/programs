//! The validators program's interface: its members and queries, its ops and votes.
pub mod protocol;
use protocol::{Adoption, Import, Start, Upgrade};
pub mod tools;
pub use abi::carrier::valset::{Grant, INVITE_NAMESPACE, Invite, registered_halo};
pub use abi::kernel::validators::{Genesis, MAX_MEMBERS, Member, QueryPolicy};
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    Enroll {
        address: Option<String>,
        halo: String,
        invite: Option<Invite>,
    },
    Leave,
    Vote(Motion),
    SetHalo {
        halo: String,
    },
    /// The member has no direct halo address: members reach it relayed or punched through.
    ClearHalo,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Motion {
    Promote {
        key: Vec<u8>,
    },
    Demote {
        key: Vec<u8>,
    },
    Remove {
        key: Vec<u8>,
    },
    Door {
        open: bool,
    },
    /// The validators' vote on an op of the program bound to `role`:
    /// on enactment the op runs on that program as the vote.
    Role {
        role: String,
        op: Vec<u8>,
    },
    Queries {
        policy: QueryPolicy,
    },
    ImportProtocol(Box<Import>),
    Upgrade(Upgrade),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Voted {
    Counted { votes: u64, needed: u64 },
    Enacted,
}

pub const PROGRAM: &str = "valset";

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Role {
    Validator,
    Resident,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Membership {
    pub key: Vec<u8>,
    pub address: Option<String>,
    pub halo: String,
    pub role: Role,
}

impl Membership {
    pub fn member(&self) -> Member {
        Member {
            key: self.key.clone(),
            address: self.address.clone(),
            halo: self.halo.clone(),
        }
    }
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[tool_about(
    "The network's members and their roles, the motions waiting for votes, and whom a key votes for."
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Validators(Vec<Vec<u8>>))]
    #[tool_query(description = "The seated validators' node keys, in key order.", example = crate::tools::validators)]
    Validators,
    #[ask(Reply::Members(Vec<Member>))]
    #[tool_query(description = "Every member, validator or resident, with its key, address and halo.", example = crate::tools::members)]
    Members,
    #[ask(Reply::Memberships(PageResponse<Membership>))]
    #[tool_query(description = "A page of the members, in key order, each with its role.", example = crate::tools::memberships)]
    Memberships { page: PageRequest },
    #[ask(Reply::Membership(Option<Membership>))]
    #[tool_query(description = "One key's membership: its address, halo and role; null for a key that is not a member.", example = crate::tools::membership)]
    Membership { key: Vec<u8> },
    #[ask(Reply::Motions { needed: u64, page: PageResponse<Pending> })]
    #[tool_query(description = "A page of non-protocol motions waiting for votes, in their bytes' order, each with the seated validators that voted for it, and how many votes pass one now.", example = crate::tools::motions)]
    Motions { page: PageRequest },
    #[ask(Reply::Voices(Vec<Vec<u8>>))]
    #[tool_query(description = "The validators a frame signed by key votes for: key itself when it is one, else the validators whose node keys sit on active program accounts that key's account manages. Empty: key does not vote.", example = crate::tools::voices)]
    Voices { key: Vec<u8> },
    #[ask(Reply::QueryPolicy(QueryPolicy))]
    #[tool_query(description = "Which queries the network answers: Signed, only queries signed by a key, or Open, unsigned ones too; a network founded before the policy existed answers Signed.", example = crate::tools::query_policy)]
    QueryPolicy,
    /// The keys of the members that have no direct halo address.
    #[ask(Reply::HaloCleared(Vec<Vec<u8>>))]
    #[tool_query(description = "The keys of members with no direct halo address, whether founded without one or cleared by the member, in key order.", example = crate::tools::halo_cleared)]
    HaloCleared,
    #[ask(Reply::ProtocolStart(Option<Start>))]
    #[tool_query(description = "The first protocol record, made at founding or by the first import vote; absent on a ledger still awaiting import.", example = crate::tools::protocol_start)]
    ProtocolStart,
    #[ask(Reply::Upgrades(PageResponse<Adoption>))]
    #[tool_query(description = "A page of enacted upgrades after the initial protocol, in activation order, including an enacted future change.", example = crate::tools::upgrades)]
    Upgrades { page: PageRequest },
    #[ask(Reply::Motions { needed: u64, page: PageResponse<Pending> })]
    #[tool_query(description = "A page of all pending motions including protocol imports and upgrades. Carries the same current quorum and voters as Motions.", example = crate::tools::ballots)]
    Ballots { page: PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Validators(Vec<Vec<u8>>),
    Members(Vec<Member>),
    Memberships(PageResponse<Membership>),
    Membership(Option<Membership>),
    Motions {
        needed: u64,
        page: PageResponse<Pending>,
    },
    Voices(Vec<Vec<u8>>),
    QueryPolicy(QueryPolicy),
    HaloCleared(Vec<Vec<u8>>),
    ProtocolStart(Option<Start>),
    Upgrades(PageResponse<Adoption>),
}

/// A motion waiting for votes, and the validators that cast one: only
/// those still seated, as the tally counts them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pending {
    pub motion: Motion,
    pub voters: Vec<Vec<u8>>,
}

/// The valset program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
}
