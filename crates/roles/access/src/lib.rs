//! The `access` role: who may write under each key of a program, by lists beside ownership's rules, and who
//! may read a whole program. Most networks leave it empty, and then it keeps nobody from anything. What the
//! kernel and a node ask the role is core's own (`abi::kernel::access`, `abi::carrier::access`).
mod asks;
pub mod examples;

pub use abi::carrier::access::{Readable, Reader};
pub use abi::kernel::access::{Action, Need, Ownership, Party, Resource};
pub use asks::{judge_own, kept_from};

use abi::ProgramId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Interface;

/// Who may write a key.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Writers {
    Anyone = 0,
    /// Whoever the list at `at` lets write, and whoever owns the key it stands on.
    Listed {
        at: String,
        owner: Option<Party>,
        list: Ownership,
    } = 1,
}

impl Writers {
    pub fn allows(&self, actor: &[Party]) -> bool {
        match self {
            Writers::Anyone => true,
            Writers::Listed { owner, list, .. } => list.allows(owner.as_ref(), actor),
        }
    }
}

/// Whose one key is, as the program that keeps it says.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub key: String,
    pub resource: Resource,
}

/// Who may write under a key from now on: said anew, or by who comes and who goes, so that what two people
/// change at the same moment both stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Letting {
    /// This list, or none of the key's own.
    Whole(Option<Ownership>) = 0,
    /// Whoever may now, less `remove`, plus `add`.
    Amended { add: Vec<Party>, remove: Vec<Party> } = 1,
}

/// A key and each one above it, the nearest first.
pub fn ancestors(key: &str) -> impl Iterator<Item = &str> {
    let cuts = key.match_indices('/').map(|(at, _)| at).collect::<Vec<_>>();
    std::iter::once(key)
        .chain(cuts.into_iter().rev().map(|at| &key[..at]))
        .filter(|at| !at.is_empty() && !at.ends_with('/'))
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A program keeps what stands under one key under another.
    #[tool_op(ends = at_once, description = "From the program whose keys they are: move every list at and below from to the same place under to, as when a path is renamed.", example = crate::examples::moved)]
    Move {
        program: ProgramId,
        from: String,
        to: String,
    } = 2,
    /// Who may write under a key.
    #[tool_op(ends = at_once, description = "Say who may write under a key. to whole is the key's own list, in place of whatever list stands on it (Owner: its owner alone; Listed: its owner and the accounts and programs listed; Anyone), or null to clear it, and whatever list covers the key then decides (Writers answers which). to amended lets some in or takes some out: whoever the list that decides the key names now, less remove, plus add, becomes the key's own list, so nothing you read earlier is sent back. With nobody left on it the owner alone writes, and a key anyone writes stays so until whole narrows it. Where nothing changes, nothing is written. The key's owner, or the program itself for its own keys. Each party named must exist. Refused unless this program fills the access role.", example = crate::examples::set_list)]
    SetList {
        program: ProgramId,
        key: String,
        to: Letting,
    } = 8,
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
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Who may write a key.
    #[ask(Reply::Writers(Writers))]
    #[tool_query(description = "Who may write a key: anyone, or the list that decides it, where it is set and whose key it is. Refused unless this program fills the access role.", example = crate::examples::writers)]
    Writers { program: ProgramId, key: String } = 2,
    /// Which programs somebody may not read.
    #[ask(Reply::Readable(Readable))]
    #[tool_query(description = "What a reader may read: every name carrying a read list whose policy does not admit the account the reader's key acts as, and, while any name carries a list, that account (an empty key, as an unsigned read, holds none). A reader that holds no account reads no listed name; whether one is answered at all is the network's query policy, which the validators' vote sets.", example = crate::examples::readable)]
    Readable { reader: Reader } = 4,
    /// Whether somebody may do something to keys of the program that asks.
    #[ask(Reply::Judged(Option<String>))]
    #[tool_query(description = "From a program, about keys of its own: whether an actor (the parties a frame acts as: an account, and the program that sent it) may do what needs name, by the rule that every op goes by before it runs: null when it may, else why not. kept says whose each key is and the list that stands where nobody set one, for each key of needs and every one above it: nobody can ask a program for that while it answers a question itself. The helper judge_own asks it. Refused unless this program fills the access role.", example = crate::examples::judge_own)]
    JudgeOwn {
        actor: Vec<Party>,
        needs: Vec<Need>,
        kept: Vec<Kept>,
    } = 7,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Writers(Writers) = 2,
    Readable(Readable) = 4,
    Judged(Option<String>) = 6,
}

/// The access role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::ACCESS);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}

#[cfg(test)]
mod tests {
    use super::Op;

    #[test]
    fn the_kernels_own_check_decodes_as_no_op_of_the_roles() {
        let check = abi::kernel::access::Ask::Check {
            program: "p".into(),
            actor: Vec::new(),
            needs: Vec::new(),
        };
        assert!(abi::decode::<Op>(&abi::encode(&check)).is_err());
    }
}
