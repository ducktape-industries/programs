//! The `ownership` program: who may write each owned key a program holds. The kernel asks it once
//! per run that wrote owned keys (`Op::Guard`); it records each new key's owner and policy and
//! admits a change only where the key's policy admits the actor. `program` adds the wasm exports.
mod adopt;
mod examples;
mod owners;
mod program;
mod rules;
#[cfg(test)]
mod tests;

use std::fmt;

use ::program::{AccountNumber, ProgramId};
use abi::role::ownership::Guard;
pub use adopt::{Adopted, Rule, adopt, again_next_block, by_itself, owner_of, rule_of, writers_of};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use owners::{acts_for, recorded_owner};
pub use program::Ownership;
pub use rules::acting_account;
use rules::{
    DEFAULTS, GROUP_STAMPS, GROUPS, LINKED, MEMBERS, ONLY_ME_POLICIES, OPEN, OWNED, POLICIES,
    POLICY_STAMPS, RECORDS,
};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ownership";
pub const OPEN_POLICY: &str = "Open";
pub const ONLY_ME: &str = "Only me";

pub type PolicyId = u64;
pub type GroupId = u64;

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Party {
    Account(AccountNumber) = 0,
    Program(ProgramId) = 1,
    // any account the group lists
    Group(GroupId) = 3,
    // the validators' vote, which acts as every party
    Vote = 4,
}

impl fmt::Display for Party {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Party::Account(number) => write!(f, "account {number}"),
            Party::Program(program) => write!(f, "program {program}"),
            Party::Group(group) => write!(f, "group #{group}"),
            Party::Vote => write!(f, "the validators' vote"),
        }
    }
}

// Who a policy lets write the items linked to it, beside their owner, who always may.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Writers {
    Anyone,
    Owner,
    Listed(Vec<Party>),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Policy {
    pub id: PolicyId,
    pub owner: Party,
    pub name: String,
    pub write: Writers,
    pub retired: bool,
    // the policy a switch moved this one's items to, which governs them from then on
    pub switched_to: Option<PolicyId>,
}

// A named set of accounts; its manager adds and removes them and renames or hands on the group.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    pub manager: Party,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Record {
    pub owner: Party,
    pub policy: PolicyId,
    pub kind: Option<String>,
}

// Where a default applies, most specific first: a kind of item, a program, everything.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Scope {
    Kind(String),
    Program(ProgramId),
    Global,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Linked {
    pub program: ProgramId,
    pub key: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ScopeDefault {
    pub scope: Scope,
    pub policy: PolicyId,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Who may write each owned key a program holds: every item has an owner and links to one of its owner's policies, which names who besides the owner may write it; the kernel asks once per run that wrote owned keys, and a write the policy does not admit is refused."
)]
pub enum Op {
    #[tool_op(description = "The kernel's alone, once per run that wrote owned keys: a key the run creates and claims as a kind is recorded as the actor's (the account the frame acts as, else the program) and linked to the actor's default for that kind, then program, then everything, else their built-in Only me; a write to a recorded key is refused unless its effective policy admits the actor; a recorded key the run dropped loses its record. A refusal writes nothing.", example = crate::examples::guard)]
    Guard(Guard),
    #[tool_op(description = "Make a policy the sender owns: a name, and who besides the owner may write the items linked to it (Anyone, the Owner alone, or the Listed parties). Returns its id.", example = crate::examples::create)]
    Create { name: String, write: Writers },
    #[tool_op(description = "Rename a policy the sender owns and change who may write its items. A built-in policy (Open, Only me) never changes.", example = crate::examples::edit)]
    Edit {
        policy: PolicyId,
        name: String,
        write: Writers,
    },
    #[tool_op(description = "Retire a policy the sender owns, not retired already, dropping every default of theirs that names it; its items stay under it. A built-in policy (Open, Only me) is never retired.", example = crate::examples::retire)]
    Retire { policy: PolicyId },
    #[tool_op(description = "Retire policy from and let policy to govern its items from then on (they stay linked to from: Record and Linked still name from, Effective follows the switch): two different policies, both the sender's, to not retired, from not switched before and not a built-in (Open, Only me).", example = crate::examples::switch)]
    Switch { from: PolicyId, to: PolicyId },
    #[tool_op(description = "Link an item the sender owns (program's owned key) to another of its owner's policies, not retired.", example = crate::examples::relink)]
    Relink {
        program: ProgramId,
        key: Vec<u8>,
        policy: PolicyId,
    },
    #[tool_op(description = "Hand an item the sender owns (program's owned key) to another account or program that exists; it keeps its policy.", example = crate::examples::transfer)]
    Transfer {
        program: ProgramId,
        key: Vec<u8>,
        to: Party,
    },
    #[tool_op(description = "Set the policy the sender's new items link to in scope (a Kind of item, a Program, or Global; the most specific wins, else their built-in Only me), or clear it with null. The policy is the sender's and not retired.", example = crate::examples::set_default)]
    SetDefault {
        scope: Scope,
        policy: Option<PolicyId>,
    },
    #[tool_op(description = "One-time, from a program: record owners for the owned rows it kept before the guard, each linked by its rule (Open: the owner's open policy; OwnerOnly: their built-in Only me; List: one policy per access list it converts, owned by the party it names). A row recorded already is left as it is unless the program itself holds it, so a second run changes nothing.", example = crate::examples::adopt)]
    Adopt { items: Vec<Adopted> },
    #[tool_op(description = "From a program, in its own message as its own account: move the record of one of its owned keys to a key that has none.", example = crate::examples::moved)]
    Moved { from_key: Vec<u8>, to_key: Vec<u8> },
    #[tool_op(description = "Rewrite the program ids ownership stores by the programs role's Renames at height, over one table's rows from first to last (null: from the first, or to the last), a call each: Records (each [program, key]) moves a renamed program's records and their links to its new id, a record kept there already staying, and follows a renamed owner; Policies (each an id) follows a renamed owner, with its list of policies and its built-ins, and each renamed program a policy lists; Defaults (each [owner, scope]) moves a default for a renamed program's scope; Converted (each [program, list]) moves the policies a renamed program's lists were converted to. Anyone: it reads the renames from the programs role, never from its sender, so running it again changes nothing.", example = crate::examples::migrate)]
    Migrate { height: u64, rows: Rows },
    #[tool_op(description = "Index the policies and defaults kept before ownership indexed which programs each names (a policy's owner and the parties it lists, a default's program scope), limit of each table's rows after the last this walk reached. Returns whether the walk is done: until it is, a program's rename holds. Anyone; running it again after the end changes nothing.", returns = bool, example = crate::examples::index)]
    Index { limit: u64 },
    #[tool_op(description = "Make a group: a name, its manager (an account, a group or the validators' vote, which the sender acts as) and the accounts it starts with, each one that exists. Returns its id. A group owns items and policies and stands in a Listed policy: any account it lists acts for it.", example = crate::examples::create_group)]
    CreateGroup {
        name: String,
        manager: Party,
        members: Vec<AccountNumber>,
    },
    #[tool_op(description = "Rename a group and hand it to a manager that exists (an account, a group or the validators' vote). Its manager, or the vote.", example = crate::examples::edit_group)]
    EditGroup {
        group: GroupId,
        name: String,
        manager: Party,
    },
    #[tool_op(description = "Add accounts that exist to a group and remove others from it. Its manager, or the vote.", example = crate::examples::set_members)]
    SetMembers {
        group: GroupId,
        add: Vec<AccountNumber>,
        remove: Vec<AccountNumber>,
    },
    #[tool_op(description = "Make a policy owned by a party that exists and that the sender acts as (themselves, a group that lists them; the vote acts as every party): a name and who besides the owner may write its items. Returns its id.", example = crate::examples::create_for)]
    CreateFor {
        owner: Party,
        name: String,
        write: Writers,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Rows {
    Records {
        first: Option<(ProgramId, Vec<u8>)>,
        last: Option<(ProgramId, Vec<u8>)>,
    },
    Policies {
        first: Option<PolicyId>,
        last: Option<PolicyId>,
    },
    Defaults {
        first: Option<(Party, Scope)>,
        last: Option<(Party, Scope)>,
    },
    Converted {
        first: Option<(ProgramId, String)>,
        last: Option<(ProgramId, String)>,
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
#[ask(Ownership)]
pub enum Query {
    #[ask(Reply::Record(Option<crate::Record>))]
    #[reads(RECORDS)]
    #[tool_query(description = "The owner, policy and kind recorded for program's owned key; null for a key with no record.", example = crate::examples::record)]
    Record { program: ProgramId, key: Vec<u8> },
    #[ask(Reply::Policy(Option<crate::Policy>))]
    #[reads(RECORDS, POLICIES)]
    #[tool_query(description = "The policy that governs program's key now: the one it links to, or, once it was switched, the policy the switches end at; null for a key with no record.", example = crate::examples::effective)]
    Effective { program: ProgramId, key: Vec<u8> },
    #[ask(Reply::Policy(Option<crate::Policy>))]
    #[reads(POLICIES)]
    #[tool_query(description = "One policy by id: its owner, name, writers, and whether it is retired or switched; null for none.", example = crate::examples::policy)]
    Policy { id: PolicyId },
    #[ask(Reply::Policies(PageResponse<crate::Policy>))]
    #[reads(OWNED, POLICIES)]
    #[tool_query(description = "A page of an owner's policies, in id order.", example = crate::examples::policies)]
    Policies { owner: Party, page: PageRequest },
    #[ask(Reply::Linked(PageResponse<crate::Linked>))]
    #[reads(LINKED)]
    #[tool_query(description = "A page of the items linked to a policy, each by program and key.", example = crate::examples::linked)]
    Linked { policy: PolicyId, page: PageRequest },
    #[ask(Reply::Defaults(PageResponse<ScopeDefault>))]
    #[reads(DEFAULTS)]
    #[tool_query(description = "A page of an owner's defaults: each a scope and the policy their new items there link to.", example = crate::examples::defaults)]
    Defaults { owner: Party, page: PageRequest },
    #[ask(Reply::Open(Option<PolicyId>))]
    #[reads(OPEN)]
    #[tool_query(description = "An owner's built-in Open policy, which lets anyone write and never changes, made the first time one of their items is adopted open; null until then.", example = crate::examples::open)]
    Open { owner: Party },
    #[ask(Reply::OnlyMe(Option<PolicyId>))]
    #[reads(ONLY_ME_POLICIES)]
    #[tool_query(description = "An owner's built-in Only me policy, which lets only the owner write and never changes: what their new items link to when no default of theirs applies, made the first time one needs it; null until then.", example = crate::examples::only_me)]
    OnlyMe { owner: Party },
    #[ask(Reply::Group(Option<crate::Group>))]
    #[reads(GROUPS)]
    #[tool_query(description = "One group by id: its name and manager; null for none.", example = crate::examples::group)]
    Group { id: GroupId },
    #[ask(Reply::Members(PageResponse<AccountNumber>))]
    #[reads(MEMBERS)]
    #[tool_query(description = "A page of a group's accounts, in number order.", example = crate::examples::members)]
    Members { group: GroupId, page: PageRequest },
    #[ask(Reply::InGroup(bool))]
    #[reads(MEMBERS)]
    #[tool_query(description = "Whether a group lists an account.", example = crate::examples::in_group)]
    InGroup {
        group: GroupId,
        account: AccountNumber,
    },
    #[ask(Reply::Admits(bool))]
    #[reads(POLICIES, MEMBERS)]
    #[tool_query(description = "Whether a policy lets an account write its items: the account is (or acts for) the owner of the policy its switches end at, or one of the writers it lists; false for no such policy.", example = crate::examples::admits)]
    Admits {
        policy: PolicyId,
        account: AccountNumber,
    },
    #[ask(Reply::Revision(Option<u64>))]
    #[reads(POLICIES, POLICY_STAMPS, GROUP_STAMPS)]
    #[tool_query(description = "A policy's revision: the largest number ownership's one network-wide edit sequence stamped on it, on each policy its switches lead to, and on each group those name as owner or writer. Any edit of one of them raises it, so a program that kept the revision it acted at sees a change by one comparison. Null for no such policy.", example = crate::examples::revision)]
    Revision { policy: PolicyId },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Record(Option<Record>),
    Policy(Option<Policy>),
    Policies(PageResponse<Policy>),
    Linked(PageResponse<Linked>),
    Defaults(PageResponse<ScopeDefault>),
    Open(Option<PolicyId>),
    OnlyMe(Option<PolicyId>),
    Group(Option<Group>),
    Members(PageResponse<AccountNumber>),
    InGroup(bool),
    Admits(bool),
    Revision(Option<u64>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let policy = |id: &PolicyId| field("policy", Value::text(format!("#{id}")));
    let (title, fields) = match op {
        Op::Guard(guard) => (
            format!("Guard · {}", guard.program),
            vec![field("writes", Value::count(guard.writes.len() as u64))],
        ),
        Op::Create { name, write } => (
            format!("New policy · {name}"),
            vec![field("write", writers(write))],
        ),
        Op::CreateFor { owner, name, write } => (
            format!("New policy · {name}"),
            vec![field("owner", party(owner)), field("write", writers(write))],
        ),
        Op::CreateGroup {
            name,
            manager,
            members,
        } => (
            format!("New group · {name}"),
            vec![
                field("manager", party(manager)),
                field("members", accounts(members)),
            ],
        ),
        Op::EditGroup {
            group,
            name,
            manager,
        } => (
            format!("Edit group · {name}"),
            vec![
                field("group", Value::text(format!("#{group}"))),
                field("manager", party(manager)),
            ],
        ),
        Op::SetMembers { group, add, remove } => (
            format!("Members · group #{group}"),
            vec![
                field("add", accounts(add)),
                field("remove", accounts(remove)),
            ],
        ),
        Op::Edit {
            policy: id,
            name,
            write,
        } => (
            format!("Edit policy · {name}"),
            vec![policy(id), field("write", writers(write))],
        ),
        Op::Retire { policy: id } => ("Remove policy".into(), vec![policy(id)]),
        Op::Switch { from, to } => (
            "Switch a policy's items".into(),
            vec![
                field("from", Value::text(format!("#{from}"))),
                field("to", Value::text(format!("#{to}"))),
            ],
        ),
        Op::Relink {
            program,
            key,
            policy: id,
        } => (
            format!("Relink · {program}"),
            vec![field("key", Value::bytes(key)), policy(id)],
        ),
        Op::Transfer { program, key, to } => (
            format!("Transfer · {program}"),
            vec![field("key", Value::bytes(key)), field("to", party(to))],
        ),
        Op::SetDefault { scope, policy: id } => {
            let scope = scoped(scope);
            let chosen = match id {
                Some(id) => Value::text(format!("#{id}")),
                None => Value::text("cleared"),
            };
            (
                format!("Default policy · {scope}"),
                vec![field("policy", chosen)],
            )
        }
        Op::Adopt { items } => (
            "Record owners from before the guard".into(),
            vec![field("items", Value::count(items.len() as u64))],
        ),
        Op::Moved { from_key, to_key } => (
            "Move a record to another key".into(),
            vec![
                field("from", Value::bytes(from_key)),
                field("to", Value::bytes(to_key)),
            ],
        ),
        Op::Migrate { height, rows } => {
            let (table, first, last) = match rows {
                Rows::Records { first, last } => {
                    let at = |(program, key): &(ProgramId, Vec<u8>)| {
                        format!("{program} {}", design::preview(key))
                    };
                    ("records", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Policies { first, last } => {
                    let at = |id: &PolicyId| format!("#{id}");
                    ("policies", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Defaults { first, last } => {
                    let at = |(owner, scope): &(Party, Scope)| format!("{owner} {}", scoped(scope));
                    ("defaults", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Converted { first, last } => {
                    let at = |(program, list): &(ProgramId, String)| format!("{program} {list}");
                    (
                        "converted lists",
                        first.as_ref().map(at),
                        last.as_ref().map(at),
                    )
                }
            };
            let bound = |bound: Option<String>, open: &str| {
                Value::text(bound.unwrap_or_else(|| open.to_owned()))
            };
            (
                format!("Migrate · {table}"),
                vec![
                    field("height", Value::text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::Index { limit } => (
            "Index".into(),
            vec![field("limit", Value::text(limit.to_string()))],
        ),
    };
    describe::Description { title, fields }
}

fn scoped(scope: &Scope) -> String {
    match scope {
        Scope::Kind(kind) => format!("kind {kind}"),
        Scope::Program(program) => format!("program {program}"),
        Scope::Global => "everything".into(),
    }
}

fn party(party: &Party) -> describe::Value {
    match party {
        Party::Account(number) => describe::Value::Account(*number),
        Party::Program(program) => describe::Value::Program(program.clone()),
        Party::Group(_) | Party::Vote => describe::Value::text(party.to_string()),
    }
}

fn accounts(accounts: &[AccountNumber]) -> describe::Value {
    describe::Value::List(
        accounts
            .iter()
            .copied()
            .map(describe::Value::Account)
            .collect(),
    )
}

fn writers(write: &Writers) -> describe::Value {
    use describe::Value;
    match write {
        Writers::Anyone => Value::text("anyone"),
        Writers::Owner => Value::text("its owner"),
        Writers::Listed(parties) => Value::List(
            std::iter::once(Value::text("its owner"))
                .chain(parties.iter().map(party))
                .collect(),
        ),
    }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Guard",
            "Create",
            "Edit",
            "Retire",
            "Switch",
            "Relink",
            "Transfer",
            "SetDefault",
            "Adopt",
            "Moved",
            "Migrate",
            "Index",
            "CreateGroup",
            "EditGroup",
            "SetMembers",
            "CreateFor"
        ]
    );
}

#[test]
fn access_asks_admits_as_ownership_encodes_it() {
    let asked = Query::Admits {
        policy: 7,
        account: 21,
    };
    let mirrored = access::OwnershipAsk::Admits {
        policy: 7,
        account: 21,
    };
    assert_eq!(abi::encode(&asked), abi::encode(&mirrored));
    let answered = abi::encode(&Reply::Admits(true));
    let mirrored = abi::encode(&access::OwnershipAnswer::Admits(true));
    assert_eq!(answered, mirrored);
}
