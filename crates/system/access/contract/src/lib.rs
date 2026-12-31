//! The access program's interface: what the access role is asked (`access_role`), at the role's tags, and
//! beside it what its own guide, the validators' vote and an upgrade send and read.
pub mod examples;

use abi::ProgramId;
pub use access_role::{
    Action, Kept, Letting, Need, Ownership, Party, Readable, Reader, Resource, Writers, ancestors,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use store::{PageRequest, PageResponse};

pub type PolicyId = u64;

pub const PROGRAM: &str = "access";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Lists of who may write under a key of a program and who may read a whole program, in force only while this program fills the access role, which most networks leave empty: programs Roles says. Where it is empty, ownership alone says who may write, everything here about writing is refused, and a list of readers keeps nobody out; something for a few to read then goes in an encrypted place, a sealed room of chat or a sealed folder of files. Where it is filled, look here to see who may write somewhere and why a write was refused, to change a write list of what you own (SetList), or to let only some read one program (SetReaders, by the validators' vote)."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "SetList with whole, as callers built before it send it.", example = examples::set)]
    Set {
        program: ProgramId,
        key: String,
        list: Option<Ownership>,
    } = 1,
    #[tool_op(ends = at_once, role = access_role::Op)]
    Move {
        program: ProgramId,
        from: String,
        to: String,
    },
    #[tool_op(ends = at_once, description = "The validators' vote alone, asked through approvals for the role access: set who reads a program or view, by its name, as an ownership policy that admits its readers (its owner and the parties it lists), or clear it with null so anyone reads it. It keeps nobody out while this program does not fill the access role. A policy that does not exist admits no one. A node answers a listed name's queries, changes and roster entry only to a reader its policy admits, and blocks, transactions and proofs only to a reader every list admits.", example = examples::set_readers)]
    SetReaders {
        program: ProgramId,
        policy: Option<PolicyId>,
    } = 5,
    #[tool_op(
        ends = at_once,
        description = "Nobody has to send it: the next page of what an upgrade began over older rows, which access books by itself. Any account."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "SetList with amended, as callers built before it send it.", example = examples::amend)]
    Amend {
        program: ProgramId,
        key: String,
        add: Vec<Party>,
        remove: Vec<Party>,
    },
    #[tool_op(ends = at_once, role = access_role::Op)]
    SetList {
        program: ProgramId,
        key: String,
        to: Letting,
    },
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
pub enum Query {
    #[ask(Reply::List(Option<Ownership>))]
    #[tool_query(description = "The list set on one key, or null when none is and one above it decides. Refused unless this program fills the access role.", example = examples::list)]
    List { program: ProgramId, key: String },
    #[ask(Reply::Resource(Resource))]
    #[tool_query(description = "Whose key it is, and the list that stands where nobody set one, as the program that keeps it answers.", example = examples::resource)]
    Resource { program: ProgramId, key: String },
    #[ask(Reply::Writers(Writers))]
    #[tool_query(role = access_role::Query)]
    Writers { program: ProgramId, key: String },
    #[ask(Reply::Lists(PageResponse<Listed>))]
    #[tool_query(description = "Every list a program's keys carry, a page at a time, in force or not.", example = examples::lists)]
    Lists {
        program: ProgramId,
        page: PageRequest,
    },
    #[ask(Reply::Readable(Readable))]
    #[tool_query(role = access_role::Query)]
    Readable { reader: Reader },
    #[ask(Reply::Readers(PageResponse<ReadList>))]
    #[tool_query(description = "Every name that carries a read list, with its policy, a page at a time, in force or not.", example = examples::readers)]
    Readers { page: PageRequest },
    #[ask(Reply::Judged(Option<String>))]
    #[tool_query(description = "Judge whether an actor (the parties a frame acts as: an account, and the program that sent it) may do what needs name on a program's keys, by the rule the kernel's check applies before every op: null when it may, else why not. Refused unless this program fills the access role. Ask it about another program's keys: it asks that program for each key's owner, so a program that is answering a query asks JudgeOwn about its own instead.", example = examples::judge)]
    Judge {
        program: ProgramId,
        actor: Vec<Party>,
        needs: Vec<Need>,
    },
    #[ask(Reply::Judged(Option<String>))]
    #[tool_query(role = access_role::Query)]
    JudgeOwn {
        actor: Vec<Party>,
        needs: Vec<Need>,
        kept: Vec<Kept>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ReadList {
    pub program: ProgramId,
    pub policy: PolicyId,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub key: String,
    pub list: Ownership,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    List(Option<Ownership>),
    Resource(Resource),
    Writers(Writers),
    Lists(PageResponse<Listed>),
    Readable(Readable),
    Readers(PageResponse<ReadList>),
    Judged(Option<String>),
}

/// The access program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::ACCESS);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[cfg(test)]
mod tests {
    use super::Op;

    #[test]
    fn the_kernels_own_check_decodes_as_no_op_of_accesss() {
        let check = abi::kernel::access::Ask::Check {
            program: "p".into(),
            actor: Vec::new(),
            needs: Vec::new(),
        };
        assert!(abi::decode::<Op>(&abi::encode(&check)).is_err());
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Set",
            "Move",
            "-",
            "-",
            "SetReaders",
            "CarryOn",
            "Amend",
            "SetList",
        ]
    );
}
