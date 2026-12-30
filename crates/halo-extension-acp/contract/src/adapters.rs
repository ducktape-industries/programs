//! The programs that know a coding agent each, and what is said of each.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_contract::Command;
use program::ProgramId;

/// What an owner of the network says of an adapter.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Choice {
    /// It is on as the code they read, and no other.
    On {
        code: BlobId,
    } = 0,
    Off = 1,
    /// Nothing: one of acp's own publisher is on as it runs, any other off.
    AsPublished = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Adapter {
    pub program: ProgramId,
    /// The code it adapts as, and none where it is off. Then the next six say nothing either.
    pub code: Option<BlobId>,
    pub product: Option<String>,
    pub name: Option<String>,
    pub maker: Option<String>,
    pub terms: Option<String>,
    /// None: nobody has seen its product answer on a network.
    pub tried: Option<Tried>,
    /// What the file its product starts by is called.
    pub files: Vec<String>,
    /// Those of one that is off, too, where an owner's choice keeps them.
    pub sign_ins: Vec<String>,
    /// Why it is off, and what ends that.
    pub off: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tried {
    pub version: String,
    pub systems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SetUp {
    pub install: String,
    pub sign_in: String,
    pub command: Command,
}
