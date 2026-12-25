//! The access program's interface: write lists found nearest-first, its check, queries and readers.
pub mod examples;
mod judge;

use abi::ProgramId;
pub use abi::carrier::access::{Readable, Reader};
pub use abi::kernel::access::{Action, Need, Ownership, Party, Resource};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use judge::{judge, judge_own, list_on};
pub use store::{PageRequest, PageResponse};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Writers {
    Anyone,
    Listed {
        at: String,
        owner: Option<Party>,
        list: Ownership,
    },
}

impl Writers {
    pub fn allows(&self, actor: &[Party]) -> bool {
        match self {
            Writers::Anyone => true,
            Writers::Listed { owner, list, .. } => list.allows(owner.as_ref(), actor),
        }
    }
}

pub fn writers<E>(
    key: &str,
    mut list: impl FnMut(&str) -> Result<Option<Ownership>, E>,
    mut resource: impl FnMut(&str) -> Result<Resource, E>,
) -> Result<Writers, E> {
    for at in ancestors(key) {
        let set = list(at)?;
        let Resource { owner, default } = resource(at)?;
        let Some(list) = set.or(default) else {
            continue;
        };
        return Ok(Writers::Listed {
            at: at.to_owned(),
            owner,
            list,
        });
    }
    Ok(Writers::Anyone)
}

pub fn ancestors(key: &str) -> impl Iterator<Item = &str> {
    let cuts = key.match_indices('/').map(|(at, _)| at).collect::<Vec<_>>();
    std::iter::once(key)
        .chain(cuts.into_iter().rev().map(|at| &key[..at]))
        .filter(|at| !at.is_empty() && !at.ends_with('/'))
}

pub type PolicyId = u64;

pub const PROGRAM: &str = "access";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Write lists by key, and who may read each program, in force only while this program fills the access role: programs Roles names what fills it, and where nothing does, setting a list or asking who writes a key is refused here, since ownership's policies alone say who may write. Use it, where it fills the role, to see who may write somewhere and why a write was refused, and to set a write list on what you own. Who may write each key another program names: each key's write list. A key's writers are the nearest list at or above it, else its program's default for its owner, else anyone."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Say a key's write list whole (Owner: its owner alone; Listed: its owner and the accounts and programs listed; Anyone), or clear it with null. It takes the place of whatever list stands, so it undoes what someone else changed since you read it: Amend sends only who comes and who goes. The key's owner, or the program itself for its own keys. Each listed account and program must exist.", example = examples::set)]
    Set {
        program: ProgramId,
        key: String,
        list: Option<Ownership>,
    } = 1,
    #[tool_op(ends = at_once, description = "The program alone: move every list at and below from to the same place under to, as when a path is renamed.", example = examples::moved)]
    Move {
        program: ProgramId,
        from: String,
        to: String,
    },
    #[tool_op(ends = at_once, description = "Refused: access follows each program rename as the programs role lands it. A renamed program's lists are found under every id it had, and each program a list names is read as the id it runs under now, so there is nothing to migrate.", example = examples::migrate)]
    Migrate {
        height: u64,
        first: Option<(ProgramId, String)>,
        last: Option<(ProgramId, String)>,
    },
    #[tool_op(ends = at_once, description = "Does nothing and returns true: a program's rename needs no index of the lists that name it. Anyone.", returns = bool, example = examples::index)]
    Index { limit: u64 },
    #[tool_op(ends = at_once, description = "The validators' vote alone: set who reads a program or view, by its name, as an ownership policy that admits its readers (Admits: its owner and the parties it lists), or clear it with null so anyone reads it. A policy that does not exist admits no one. A node answers a listed name's queries, changes and roster entry only to a reader its policy admits, and blocks, transactions and proofs only to a reader every list admits.", example = examples::set_readers)]
    SetReaders {
        program: ProgramId,
        policy: Option<PolicyId>,
    },
    #[tool_op(
        ends = at_once,
        description = "The next page of what access' rows from earlier builds need. An upgrade starts it and access books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Let parties write a key, or stop letting them, by what is to change: whoever the list that decides it names now (the key's own, else the nearest above it, else its default), less remove, plus add, becomes the key's own list, so nothing you read earlier is sent back. With nobody left on it the owner alone writes. A key anyone writes stays so: Set narrows it. Where nothing changes, nothing is written. The key's owner, or the program itself for its own keys. Each party named must exist.", example = examples::amend)]
    Amend {
        program: ProgramId,
        key: String,
        add: Vec<Party>,
        remove: Vec<Party>,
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
    #[tool_query(description = "The list set on one key, or null when none is.", example = examples::list)]
    List { program: ProgramId, key: String },
    #[ask(Reply::Resource(Resource))]
    #[tool_query(description = "What the program answers for a key: its owner and its default list.", example = examples::resource)]
    Resource { program: ProgramId, key: String },
    #[ask(Reply::Writers(Writers))]
    #[tool_query(description = "Who writes a key: anyone, or the list that decides it, where it is set and whose key it is.", example = examples::writers)]
    Writers { program: ProgramId, key: String },
    #[ask(Reply::Lists(PageResponse<Listed>))]
    #[tool_query(description = "Every list a program's keys carry, a page at a time.", example = examples::lists)]
    Lists {
        program: ProgramId,
        page: PageRequest,
    },
    #[ask(Reply::Readable(Readable))]
    #[tool_query(description = "What a reader may read: every name carrying a read list whose policy does not admit the account the reader's key acts as, and, while any name carries a list, that account (an empty key, as an unsigned read, holds none). A reader that holds no account reads no listed name; whether one is answered at all is the network's query policy, which valset answers (QueryPolicy) and its validators' vote sets.", example = examples::readable)]
    Readable { reader: Reader },
    #[ask(Reply::Readers(PageResponse<ReadList>))]
    #[tool_query(description = "Every name that carries a read list, with its policy, a page at a time.", example = examples::readers)]
    Readers { page: PageRequest },
    #[ask(Reply::Judged(Option<String>))]
    #[tool_query(description = "Judge whether an actor (the parties a frame acts as: an account, and the program that sent it) may do what needs name on a program's keys, by the rule the kernel's check applies before every op: null when it may, else why not. Ask it about another program's keys: it asks that program for each key's owner, so a program that is answering a query and asks it about its own keys is refused, and judges those itself (access_contract::judge_own, by the same rule).", example = examples::judge)]
    Judge {
        program: ProgramId,
        actor: Vec<Party>,
        needs: Vec<Need>,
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
            "Migrate",
            "Index",
            "SetReaders",
            "CarryOn",
            "Amend",
        ]
    );
}
