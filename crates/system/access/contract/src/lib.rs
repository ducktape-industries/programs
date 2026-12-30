//! The access program's interface: write lists found nearest-first, its check, queries and readers.
pub mod examples;
mod judge;

use abi::ProgramId;
pub use abi::carrier::access::{Readable, Reader};
pub use abi::kernel::access::{Action, Need, Ownership, Party, Resource};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use judge::{judge, judge_own, list_on};
use program::{Error, QueryCtx, unexpected_reply};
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

/// Whether a read list keeps `reader` from what `program` answers, asked of the access role: nobody is
/// kept from anything where none fills it. A node judges this itself for whoever has an account, and on
/// a network that answers its own alone lets everybody else ask what a program answers anyone, lists or
/// not, so whatever answers those asks here.
pub fn kept_from(ctx: &QueryCtx, reader: Reader, program: &str) -> Result<bool, Error> {
    let Some(access) = ctx.env().roles.get(abi::role::ACCESS).cloned() else {
        return Ok(false);
    };
    let unread = match ctx.query::<Query, Reply>(&access, &Query::Readable { reader })? {
        Reply::Readable(readable) => readable.unread,
        other => return Err(unexpected_reply(&access, "Readable", &other)),
    };
    for name in &unread {
        if ctx.same_program(name, program)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub type PolicyId = u64;

pub const PROGRAM: &str = "access";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Lists of who may write under a key of a program and who may read a whole program, in force only while this program fills the access role, which most networks leave empty: programs Roles says. Where it is empty, ownership alone says who may write, everything here about writing is refused, and a list of readers keeps nobody out; something for a few to read then goes in an encrypted place, a sealed room of chat or a sealed folder of files. Where it is filled, look here to see who may write somewhere and why a write was refused, to change a write list of what you own (Amend), or to let only some read one program (SetReaders, by the validators' vote)."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Say a key's write list whole (Owner: its owner alone; Listed: its owner and the accounts and programs listed; Anyone), or clear it with null, and the nearest list above it decides again. It takes the place of whatever list stands, so it undoes what someone else changed since you read it: Amend sends only who comes and who goes. The key's owner, or the program itself for its own keys. Each listed account and program must exist. Refused unless this program fills the access role.", example = examples::set)]
    Set {
        program: ProgramId,
        key: String,
        list: Option<Ownership>,
    } = 1,
    #[tool_op(ends = at_once, description = "From the program whose keys they are: move every list at and below from to the same place under to, as when a path is renamed.", example = examples::moved)]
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
    #[tool_op(ends = at_once, description = "Let parties write a key, or stop letting them, by what is to change: whoever the list that decides it names now (the key's own, else the nearest above it, else its default), less remove, plus add, becomes the key's own list, so nothing you read earlier is sent back. With nobody left on it the owner alone writes. A key anyone writes stays so: Set narrows it. Where nothing changes, nothing is written. The key's owner, or the program itself for its own keys. Each party named must exist. Refused unless this program fills the access role.", example = examples::amend)]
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
    #[tool_query(description = "The list set on one key, or null when none is and one above it decides. Refused unless this program fills the access role.", example = examples::list)]
    List { program: ProgramId, key: String },
    #[ask(Reply::Resource(Resource))]
    #[tool_query(description = "Whose key it is, and the list that stands where nobody set one, as the program that keeps it answers.", example = examples::resource)]
    Resource { program: ProgramId, key: String },
    #[ask(Reply::Writers(Writers))]
    #[tool_query(description = "Who may write a key: anyone, or the list that decides it, where it is set and whose key it is. Refused, naming ownership, unless this program fills the access role.", example = examples::writers)]
    Writers { program: ProgramId, key: String },
    #[ask(Reply::Lists(PageResponse<Listed>))]
    #[tool_query(description = "Every list a program's keys carry, a page at a time, in force or not.", example = examples::lists)]
    Lists {
        program: ProgramId,
        page: PageRequest,
    },
    #[ask(Reply::Readable(Readable))]
    #[tool_query(description = "What a reader may read: every name carrying a read list whose policy does not admit the account the reader's key acts as, and, while any name carries a list, that account (an empty key, as an unsigned read, holds none). A reader that holds no account reads no listed name; whether one is answered at all is the network's query policy, which valset answers (QueryPolicy) and its validators' vote sets.", example = examples::readable)]
    Readable { reader: Reader },
    #[ask(Reply::Readers(PageResponse<ReadList>))]
    #[tool_query(description = "Every name that carries a read list, with its policy, a page at a time, in force or not.", example = examples::readers)]
    Readers { page: PageRequest },
    #[ask(Reply::Judged(Option<String>))]
    #[tool_query(description = "Judge whether an actor (the parties a frame acts as: an account, and the program that sent it) may do what needs name on a program's keys, by the rule the kernel's check applies before every op: null when it may, else why not. Refused unless this program fills the access role. Ask it about another program's keys: it asks that program for each key's owner, so a program that is answering a query and asks it about its own keys is refused, and judges those itself (access_contract::judge_own, by the same rule).", example = examples::judge)]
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
            "-",
            "-",
            "SetReaders",
            "CarryOn",
            "Amend",
        ]
    );
}
