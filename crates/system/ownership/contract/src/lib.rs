//! The ownership program's interface: the guard the kernel sends it for each run's owned writes.
pub mod absent;
pub mod adopt;
pub mod examples;
mod owners;
mod rules;
pub mod signer;

pub use abi::kernel::ownership::{Guard, Write, follows_key, record_key};
pub use absent::{Amended, MembersSet};
use access_contract::Party as Lister;
pub use adopt::{adopt, owner_of, rule_of, writers_of};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use owners::{accounts_of, acts_for, recorded, recorded_owner, watch};
use program::{AccountNumber, Error, ProgramId, QueryCtx, code, unexpected_reply};
pub use rules::acting_account;
use std::fmt;
use store::{Map, Set};
pub use store::{PageRequest, PageResponse, PageRows};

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

impl Writers {
    // These writers with `add` let in and `remove` taken out. Where anyone writes, anyone still does.
    pub fn amended(self, add: &[Party], remove: &[Party]) -> Writers {
        let listed = match self {
            Writers::Anyone => return Writers::Anyone,
            Writers::Owner if add.is_empty() => return Writers::Owner,
            Writers::Owner => Vec::new(),
            Writers::Listed(parties) => parties,
        };
        let stay = listed.into_iter().filter(|party| !remove.contains(party));
        let mut parties: Vec<Party> = stay.collect();
        for party in add {
            if !parties.contains(party) {
                parties.push(party.clone());
            }
        }
        Writers::Listed(parties)
    }

    // The same for one item, whose last party taken out leaves its owner alone.
    pub fn amended_for_item(self, add: &[Party], remove: &[Party]) -> Writers {
        match self.amended(add, remove) {
            Writers::Listed(parties) if parties.is_empty() => Writers::Owner,
            write => write,
        }
    }

    // Whether both let the same parties write, in whatever order each lists them.
    pub fn lets_the_same(&self, other: &Writers) -> bool {
        match (self, other) {
            (Writers::Listed(one), Writers::Listed(other)) => {
                let within =
                    |some: &[Party], all: &[Party]| some.iter().all(|party| all.contains(party));
                within(one, other) && within(other, one)
            }
            (one, other) => one == other,
        }
    }
}

// Who `Op::Regrant` lets write beside the owner; the parties themselves are its `add` and `remove`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reach {
    Anyone,
    Owner,
    Listed,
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
    "Shared permission policies, which are the sharing rules here, and groups: who besides an owner may write what they own. A team is a group here, people under one name that a policy lets in together, not a chat room. Use it to make a team, find one or change who is in it, give a team write access in one place, or hand an item to a new owner. The people who own this network are a group too: Owners names it, and its manager or the validators' vote adds someone (SetMembers), who becomes no validator by it. Who may write each owned key a program holds: every item has an owner and links to one of its owner's policies, which names who besides the owner may write it; the kernel asks once per run that wrote owned keys, and a write the policy does not admit is refused."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a policy the sender owns: a name, and who besides the owner may write the items linked to it (Anyone, the Owner alone, or the Listed parties). It covers the sender's items alone: for someone else's, that person sends it (approvals asks them). Returns its id.", returns = PolicyId, example = crate::examples::create)]
    Create { name: String, write: Writers } = 1,
    #[tool_op(ends = at_once, description = "Say a policy the sender owns whole: its name and who may write its items, in place of whatever either is now, so it undoes what someone else changed since you read it. Amend and Regrant send only what is to change. Refused for a policy whose items were switched to another one, which it names. A built-in policy (Open, Only me) never changes.", example = crate::examples::edit)]
    Edit {
        policy: PolicyId,
        name: String,
        write: Writers,
    },
    #[tool_op(ends = at_once, description = "Retire a policy the sender owns, dropping every default of theirs that names it; its items stay under it. One retired already stays so, and one whose items were switched to another is refused, naming that one. A built-in policy (Open, Only me) is never retired.", example = crate::examples::retire)]
    Retire { policy: PolicyId },
    #[tool_op(ends = at_once, description = "Retire policy from and let policy to govern its items from then on (they stay linked to from: Record and Linked still name from, Effective follows the switch): two different policies, both the sender's, to not retired, from not switched to a third one before and not a built-in (Open, Only me). One switched to to already changes nothing.", example = crate::examples::switch)]
    Switch { from: PolicyId, to: PolicyId },
    #[tool_op(ends = at_once, description = "Link an item the sender owns to another of its owner's policies, not retired: from then on that policy says who beside the owner writes it. key is the item's key as its program keeps it, in hex: the program's own queries answer it, Linked lists it for each item of a policy, and a refused write of the item names it.", example = crate::examples::relink)]
    Relink {
        program: ProgramId,
        key: Vec<u8>,
        policy: PolicyId,
    },
    #[tool_op(ends = at_once, description = "Hand an item the sender owns (key is the item's key as its program keeps it, in hex: the program's own queries answer it, Linked lists it for each item of a policy, and a refused write of the item names it) to another party that exists (an account, a program, a group or the validators' vote). It leaves its former owner's policy, which no longer lets anyone write it whatever they make of that policy later, and links to the new owner's as a new item of theirs would: their most specific default (SetDefault), else their built-in Only me. An item that is that party's already stays as it is.", example = crate::examples::transfer)]
    Transfer {
        program: ProgramId,
        key: Vec<u8>,
        to: Party,
    },
    #[tool_op(ends = at_once, description = "Set the policy the sender's new items link to in scope (a Kind of item, a Program, or Global; the most specific wins, else their built-in Only me), or clear it with null. It says who may write what the sender makes from now on, and nothing of what anyone else makes: an agent asked for this by a person has that person sign it, and the Create before it (approvals asks them). The policy is one of the sender's own, by its number, and not retired: a team is no policy, and Create makes one that lists it.", example = crate::examples::set_default)]
    SetDefault {
        scope: Scope,
        policy: Option<PolicyId>,
    },
    #[tool_op(ends = at_once, description = "From a program: record owners for owned rows of its own that no claim recorded, those it kept before the guard or wrote with no claim since the owner's default policy would not say who writes them, each linked by its rule (Open: the owner's open policy; OwnerOnly: their built-in Only me; List: one policy per list, by the name the program gives it, owned by the party it names). A row recorded already is left as it is unless the program itself holds it, so a second run changes nothing.", example = crate::examples::adopt)]
    Adopt { items: Vec<Adopted> },
    #[tool_op(ends = at_once, description = "From a program, in its own message as its own account: move the record of one of its owned keys to a key that has none.", example = crate::examples::moved)]
    Moved { from_key: Vec<u8>, to_key: Vec<u8> } = 9,
    #[tool_op(ends = at_once, description = "Make a group, which is how a team is made: a name, its manager, who alone changes it and who is in it from then on (an account, a group or the validators' vote), and the accounts it starts with, each one that exists. For a team that a person asks you for, the manager is that person, not you. Any account. Returns its id. A group owns items and policies and stands in a Listed policy: any account it lists acts for it.", returns = GroupId, example = crate::examples::create_group)]
    CreateGroup {
        name: String,
        manager: Party,
        members: Vec<AccountNumber>,
    } = 12,
    #[tool_op(ends = at_once, description = "Say a group whole: its name and its manager, one that exists (an account, a group or the validators' vote), in place of whatever either is now. AmendGroup changes one and leaves the other. Its manager, or the vote.", example = crate::examples::edit_group)]
    EditGroup {
        group: GroupId,
        name: String,
        manager: Party,
    },
    #[tool_op(ends = at_once, description = "Add accounts that exist to a group and remove others from it. Its manager, or the vote. Returns not_members: whom it was to remove who was not in it, so a number that was a guess shows.", returns = MembersSet, example = crate::examples::set_members)]
    SetMembers {
        group: GroupId,
        add: Vec<AccountNumber>,
        remove: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Make a policy owned by a party that exists and that the sender acts as (themselves, a group that lists them; the vote acts as every party): a name and who besides the owner may write its items. Returns its id.", returns = PolicyId, example = crate::examples::create_for)]
    CreateFor {
        owner: Party,
        name: String,
        write: Writers,
    },
    #[tool_op(ends = at_once, description = "From a program, in its own message as its own account: let program to take the records of its owned keys onto keys of its own (Take), owner and policy kept, until it withdraws.", example = crate::examples::offer)]
    Offer { to: ProgramId },
    #[tool_op(ends = at_once, description = "From a program, in its own message as its own account: withdraw its offer of records to program to.", example = crate::examples::withdraw)]
    Withdraw { to: ProgramId },
    #[tool_op(ends = at_once, description = "From a program, in its own message as its own account: take the record of each of from's keys onto a key of its own that has none (each pair [from's key, its own key]), keeping its owner, policy and kind; from offered it (Offer). A key from keeps no record of is passed over.", example = crate::examples::take)]
    Take {
        from: ProgramId,
        keys: Vec<(Vec<u8>, Vec<u8>)>,
    },
    #[tool_op(ends = at_once, description = "From a program, in its own message as its own account: be told each time one of its owned keys is handed to another owner (Transfer), as a message of deliver followed by the borsh of a KeyEvent. The event names the key; whose it is now is Record's to say. A refusal of that message never undoes the transfer. An empty deliver stops it.", example = crate::examples::watch)]
    Watch { deliver: Vec<u8> },
    #[tool_op(ends = at_once, description = "Name the group whose members own this network, in place of the one named before. The programs its owners manage go by this group: harness, model and profile always, and speech where its params name no account. Refused for a group that does not exist. The validators' vote alone, asked through approvals AskFrom as target vote with the role ownership and this op.", example = crate::examples::name_owners)]
    NameOwners { group: GroupId },
    #[tool_op(
        ends = at_once,
        description = "The next page of what ownership's rows from earlier builds need. An upgrade starts it and ownership books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Change a policy the sender owns by what is to change: its name where one is given, the parties to add to the ones it lists and the ones to remove. Everyone else it lists stays as they are now, so nothing you read earlier is sent back. A party listed already, or gone already, changes nothing; one in both add and remove stays. A policy that lets its Owner alone write comes to list what is added. One that lets Anyone write lets every party write already and goes on doing so: Regrant narrows it. Refused for a policy whose items were switched to another one, which it names. A built-in policy (Open, Only me) never changes. Returns not_listed: whom it was to remove and did not find there, so a number that was a guess shows.", returns = Amended, example = crate::examples::amend)]
    Amend {
        policy: PolicyId,
        name: Option<String>,
        add: Vec<Party>,
        remove: Vec<Party>,
    },
    #[tool_op(ends = at_once, description = "Pick anew who may write the items of a policy the sender owns: Anyone, the Owner alone, or the Listed parties, which are the ones it lists now (none where it listed nobody), less remove, plus add. Its name changes only where one is given. Two who narrow one policy to a list at once both have their parties on it. Refused for a policy whose items were switched to another one, which it names. A built-in policy (Open, Only me) never changes. Returns not_listed: whom it was to remove and did not find there, so a number that was a guess shows.", returns = Amended, example = crate::examples::regrant)]
    Regrant {
        policy: PolicyId,
        name: Option<String>,
        to: Reach,
        add: Vec<Party>,
        remove: Vec<Party>,
    },
    #[tool_op(ends = at_once, description = "Rename a group, hand it to a manager that exists (an account, a group or the validators' vote), or both: what is null stays as it is now. Its manager, or the vote.", example = crate::examples::amend_group)]
    AmendGroup {
        group: GroupId,
        name: Option<String>,
        manager: Option<Party>,
    },
    #[tool_op(ends = at_once, description = "Let parties write one item the sender owns, or stop letting them, without touching the other items on its policy: whoever its policy lists now, less remove, plus add. key is the item's key as its program keeps it, in hex: the program's own queries answer it, Linked lists it for each item of a policy, and a refused write of the item names it. The item links to like where that is a policy of its owner's that says exactly this now and is not retired, and otherwise to a new policy of its owner's called name. With nobody left on the list its owner alone writes it. An item anyone writes stays so: link it to a narrower policy (Relink). Where nothing changes, nothing is made. Returns not_listed: whom it was to remove and did not find there, so a number that was a guess shows.", returns = Amended, example = crate::examples::amend_item)]
    AmendItem {
        program: ProgramId,
        key: Vec<u8>,
        name: String,
        add: Vec<Party>,
        remove: Vec<Party>,
        like: Option<PolicyId>,
    },
}

// What ownership tells a program that watches its own keys, after the bytes its `Watch` named.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum KeyEvent {
    Transferred { key: Vec<u8> },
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
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Record(Option<crate::Record>))]
    #[tool_query(description = "The owner, policy and kind recorded for program's owned key; null for a key with no record.", example = crate::examples::record)]
    Record { program: ProgramId, key: Vec<u8> },
    #[ask(Reply::Policy(Option<crate::Policy>))]
    #[tool_query(description = "The policy that governs program's key now: the one it links to, or, once it was switched, the policy the switches end at; null for a key with no record. An item asked for by its name alone (a path) is refused with its whole key.", example = crate::examples::effective)]
    Effective { program: ProgramId, key: Vec<u8> },
    #[ask(Reply::Policy(Option<crate::Policy>))]
    #[tool_query(description = "One policy by id: its owner, name, writers, and whether it is retired or switched; null for none.", example = crate::examples::policy)]
    Policy { id: PolicyId },
    #[ask(Reply::Policies(PageResponse<crate::Policy>))]
    #[tool_query(description = "A page of an owner's policies, in id order, each by its name and whom it lets write: where to look for a sharing rule someone names (owner is that person, {account: n}).", example = crate::examples::policies)]
    Policies { owner: Party, page: PageRequest },
    #[ask(Reply::Linked(PageResponse<crate::Linked>))]
    #[tool_query(description = "A page of the items linked to a policy, each by program and key.", example = crate::examples::linked)]
    Linked { policy: PolicyId, page: PageRequest },
    #[ask(Reply::Defaults(PageResponse<ScopeDefault>))]
    #[tool_query(description = "A page of an owner's defaults: each a scope and the policy their new items there link to.", example = crate::examples::defaults)]
    Defaults { owner: Party, page: PageRequest },
    #[ask(Reply::Open(Option<PolicyId>))]
    #[tool_query(description = "An owner's built-in Open policy, which lets anyone write and never changes, made the first time one of their items is adopted open; null until then.", example = crate::examples::open)]
    Open { owner: Party },
    #[ask(Reply::OnlyMe(Option<PolicyId>))]
    #[tool_query(description = "An owner's built-in Only me policy, which lets only the owner write and never changes: what their new items link to when no default of theirs applies, made the first time one needs it; null until then.", example = crate::examples::only_me)]
    OnlyMe { owner: Party },
    #[ask(Reply::Group(Option<crate::Group>))]
    #[tool_query(description = "One group by id: its name and manager; null for none. Groups finds the id of one known by its name.", example = crate::examples::group)]
    Group { id: GroupId },
    #[ask(Reply::Members(PageResponse<AccountNumber>))]
    #[tool_query(description = "A page of a group's accounts, in number order.", example = crate::examples::members)]
    Members { group: GroupId, page: PageRequest },
    #[ask(Reply::InGroup(bool))]
    #[tool_query(description = "Whether a group lists an account.", example = crate::examples::in_group)]
    InGroup {
        group: GroupId,
        account: AccountNumber,
    },
    #[ask(Reply::Admits(bool))]
    #[tool_query(description = "Whether a policy lets an account write its items: the account is (or acts for) the owner of the policy its switches end at, or one of the writers it lists; false for no such policy.", example = crate::examples::admits)]
    Admits {
        policy: PolicyId,
        account: AccountNumber,
    },
    #[ask(Reply::Revision(Option<u64>))]
    #[tool_query(description = "A policy's revision: the largest number ownership's one network-wide edit sequence stamped on it, on each policy its switches lead to, and on each group those name as owner or writer. Any edit of one of them raises it, so a program that kept the revision it acted at sees a change by one comparison. Null for no such policy.", example = crate::examples::revision)]
    Revision { policy: PolicyId },
    #[ask(Reply::Watching(Option<Vec<u8>>))]
    #[tool_query(description = "The bytes that open each message by which ownership tells program that a key of its was handed over, as the program's own Watch set them; null for a program that does not watch.", example = crate::examples::watching)]
    Watching { program: ProgramId },
    #[ask(Reply::Owners(Option<GroupId>))]
    #[tool_query(description = "The group whose members own this network, as the validators' vote named it (NameOwners); null while none is named. It answers a group's number: Members lists who is in it, and its manager, or the vote, puts someone in or takes them out (SetMembers).", example = crate::examples::owners)]
    Owners,
    #[ask(Reply::SwitchedInto(PageRows<PolicyId>))]
    #[tool_query(description = "A page of the policies whose items were switched straight to a policy, in id order; the ones switched to those are asked of each in turn.", example = crate::examples::switched_into)]
    SwitchedInto { policy: PolicyId, page: PageRequest },
    #[ask(Reply::Groups(PageRows<crate::Group>))]
    #[tool_query(description = "Every group (team) of this network in number order, a page at a time: each one's number, name and manager. A person names a team by its name, and every op and query here takes its number, so find it here. Names need not be unique: the manager tells two of one name apart.", example = crate::examples::groups)]
    Groups { page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of ownership links, sorted and deduplicated, a page at a time: [policy, <id>] reads as who may write by that policy now, by name, then its name and number, and [group, <id>] as the group's name and number; null for one that is not kept or any other path. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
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
    Watching(Option<Vec<u8>>),
    Owners(Option<GroupId>),
    SwitchedInto(PageRows<PolicyId>),
    Groups(PageRows<Group>),
    LinkPreviews(::store::labels::Labels),
}

pub fn network_owners(ctx: &QueryCtx) -> Result<Option<GroupId>, Error> {
    let Some(guardian) = ctx.env().role(abi::role::OWNERSHIP).ok().cloned() else {
        return Ok(None);
    };
    match ctx.query::<Query, Reply>(&guardian, &Query::Owners) {
        Ok(Reply::Owners(group)) => Ok(group),
        Ok(other) => Err(unexpected_reply(&guardian, "Owners", &other)),
        Err(unseated) if unseated.code == code::UNKNOWN_PROGRAM => Ok(None),
        Err(failed) => Err(failed),
    }
}

pub fn network_owners_or(
    ctx: &QueryCtx,
    named_before: &store::Item<GroupId>,
) -> Result<Option<GroupId>, Error> {
    match network_owners(ctx)? {
        None => named_before.get(ctx),
        named => Ok(named),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Adopted {
    pub key: Vec<u8>,
    pub owner: Party,
    pub kind: Option<String>,
    pub rule: Rule,
}

// Who may write the row, as a policy: anyone (the owner's open policy), its owner alone (their
// "Only me"), or the list the program knows as `at`, owned by `by` (one policy per list).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Rule {
    Open,
    OwnerOnly,
    List {
        at: String,
        write: Writers,
        by: Party,
    },
}

impl From<Lister> for Party {
    fn from(party: Lister) -> Party {
        match party {
            Lister::Account(number) => Party::Account(number),
            Lister::Program(program) => Party::Program(program),
        }
    }
}

pub const POLICIES: Map<PolicyId, Policy> = Map::new("policy/");

// each owner's policies, by the owner's borsh
pub const OWNED: Set<(Vec<u8>, PolicyId)> = Set::new("owned/");

pub const OPEN: Map<Vec<u8>, PolicyId> = Map::new("open/");

pub const RECORDS: Map<(ProgramId, Vec<u8>), Record> = Map::new("record/");

pub const LINKED: Set<(PolicyId, ProgramId, Vec<u8>)> = Set::new("linked/");

// (owner's borsh, scope's borsh) → the policy a new item there links to
pub const DEFAULTS: Map<(Vec<u8>, Vec<u8>), PolicyId> = Map::new("default/");

pub const ONLY_ME_POLICIES: Map<Vec<u8>, PolicyId> = Map::new("migrated/");

pub const GROUPS: Map<GroupId, Group> = Map::new("group/");

pub const MEMBERS: Set<(GroupId, AccountNumber)> = Set::new("member/");

pub const POLICY_STAMPS: Map<PolicyId, u64> = Map::new("policy-stamp/");

pub const GROUP_STAMPS: Map<GroupId, u64> = Map::new("group-stamp/");

/// The ownership program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::OWNERSHIP);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[cfg(test)]
mod tests {
    use super::{Guard, Op};

    #[test]
    fn the_kernels_own_guard_decodes_as_no_op_of_ownerships() {
        let guard = abi::kernel::ownership::Ask::Guard(Guard {
            program: "p".into(),
            origin: abi::Origin::System,
            sender: None,
            writes: Vec::new(),
        });
        assert!(abi::decode::<Op>(&abi::encode(&guard)).is_err());
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Create",
            "Edit",
            "Retire",
            "Switch",
            "Relink",
            "Transfer",
            "SetDefault",
            "Adopt",
            "Moved",
            "-",
            "-",
            "CreateGroup",
            "EditGroup",
            "SetMembers",
            "CreateFor",
            "Offer",
            "Withdraw",
            "Take",
            "Watch",
            "NameOwners",
            "CarryOn",
            "Amend",
            "Regrant",
            "AmendGroup",
            "AmendItem",
        ]
    );
}
