//! Every table the program keeps, named in its interface with the row it holds.
use ::program::schema::Table;
use ::program::{AccountNumber, ProgramId};
use ownership_contract::{Group, GroupId, Policy, PolicyId, Record};
use store::{Indexed, Item, Map, Renamed, Set};

pub const POLICIES: Map<PolicyId, Policy> = Map::new("policy/");

/// Each owner's policies, by the owner's borsh.
pub const OWNED: Set<(Vec<u8>, PolicyId)> = Set::new("owned/");

pub const OPEN: Map<Vec<u8>, PolicyId> = Map::new("open/");

pub const RECORDS: Map<(ProgramId, Vec<u8>), Record> = Map::new("record/");

pub const LINKED: Set<(PolicyId, ProgramId, Vec<u8>)> = Set::new("linked/");

/// (owner's borsh, scope's borsh) → the policy a new item there links to.
pub const DEFAULTS: Map<(Vec<u8>, Vec<u8>), PolicyId> = Map::new("default/");

pub const ONLY_ME_POLICIES: Map<Vec<u8>, PolicyId> = Map::new("migrated/");

pub const GROUPS: Map<GroupId, Group> = Map::new("group/");

pub const MEMBERS: Set<(GroupId, AccountNumber)> = Set::new("member/");

pub const POLICY_STAMPS: Map<PolicyId, u64> = Map::new("policy-stamp/");

pub const GROUP_STAMPS: Map<GroupId, u64> = Map::new("group-stamp/");

pub(crate) const NEXT: Item<PolicyId> = Item::new("next");

pub(crate) const CONVERTED: Map<(ProgramId, String), PolicyId> = Map::new("converted/");

pub(crate) const FOLLOWS: Map<ProgramId, ProgramId> = Map::new("follows/");

pub(crate) const MOVED: Map<ProgramId, ProgramId> = Map::new("moved/");

pub(crate) const OFFERS: Set<(ProgramId, ProgramId)> = Set::new("offer/");

pub(crate) const NEXT_GROUP: Item<GroupId> = Item::new("next-group");

pub(crate) const EDITS: Item<u64> = Item::new("edits");

pub(crate) const OWNERS: Item<GroupId> = Item::new("owners");

/// The programs built before `resource`'s `ChangedHands` that are told when a key of theirs is handed
/// over, each with the bytes its messages open with.
pub(crate) const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("watcher/");

pub(crate) const NAMES: Renamed = Renamed::new("program-name/");

pub(crate) const SWITCHED: Set<(PolicyId, PolicyId)> = Set::new("switched/");

pub(crate) const SWITCHES_NOTED: Indexed = Indexed::new("switched-noted");

/// Each policy that isn't retired, by its owner and a hash of whom it lets write: an item that is to
/// let just them write links to it.
pub(crate) const SAYS: Set<(Vec<u8>, [u8; 32], PolicyId)> = Set::new("says/");

pub(crate) const SAYS_NOTED: Indexed = Indexed::new("says-noted");

pub(crate) const TABLES: &[Table] = &[
    POLICIES.table(),
    OWNED.table(),
    OPEN.table(),
    RECORDS.table(),
    LINKED.table(),
    DEFAULTS.table(),
    ONLY_ME_POLICIES.table(),
    GROUPS.table(),
    MEMBERS.table(),
    POLICY_STAMPS.table(),
    GROUP_STAMPS.table(),
    NEXT.table(),
    CONVERTED.table(),
    FOLLOWS.table(),
    MOVED.table(),
    OFFERS.table(),
    WATCHERS.table(),
    NEXT_GROUP.table(),
    OWNERS.table(),
    EDITS.table(),
    NAMES.table(),
    SWITCHED.table(),
    SWITCHES_NOTED.table(),
    SAYS.table(),
    SAYS_NOTED.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
