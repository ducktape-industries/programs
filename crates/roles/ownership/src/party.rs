//! Who owns, who writes, and what a policy and a group say.
use std::fmt;

use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{PageRequest, PageRows};

pub type PolicyId = u64;

pub type GroupId = u64;

/// What the policy that lets its owner alone write is called where the program made it by itself.
pub const ONLY_ME: &str = "Only me";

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
    /// Any account the group lists.
    Group(GroupId) = 3,
    /// The validators' vote, which acts as every party.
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

/// Who a policy lets write the items linked to it, beside their owner, who always may.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Writers {
    Anyone,
    Owner,
    Listed(Vec<Party>),
}

impl Writers {
    /// These writers with `add` let in and `remove` taken out. Where anyone writes, anyone still does.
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

    /// The same for one item, whose last party taken out leaves its owner alone.
    pub fn amended_for_item(self, add: &[Party], remove: &[Party]) -> Writers {
        match self.amended(add, remove) {
            Writers::Listed(parties) if parties.is_empty() => Writers::Owner,
            write => write,
        }
    }

    /// Whether both let the same parties write, in whatever order each lists them.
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

    /// Those of `parties` these writers do not list.
    pub fn missing(&self, parties: &[Party]) -> Vec<Party> {
        let listed = match self {
            Writers::Listed(listed) => listed.as_slice(),
            Writers::Anyone | Writers::Owner => &[],
        };
        let missing = parties.iter().filter(|party| !listed.contains(party));
        missing.cloned().collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Policy {
    pub id: PolicyId,
    pub owner: Party,
    pub name: String,
    pub write: Writers,
    pub retired: bool,
    /// The policy that says who writes this one's items from now on, where it handed them over.
    pub switched_to: Option<PolicyId>,
}

/// Which group is meant.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum WhichGroup {
    /// The one whose members own this network.
    Owners = 0,
    Number(GroupId) = 1,
}

/// Which of a group's accounts are asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum WhichMembers {
    /// All, a page at a time, by number.
    All(PageRequest) = 0,
    /// Those of these that it lists.
    These(Vec<AccountNumber>) = 1,
}

/// A named set of accounts, and those of them that were asked for; its manager adds and removes them,
/// renames it and hands it on. It crosses in an `Open`, so it may gain fields at its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Grouped {
    pub id: GroupId,
    pub name: String,
    pub manager: Party,
    pub members: PageRows<AccountNumber>,
}

/// What a rule is asked of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Of {
    /// One item, by the program that keeps it and its key there.
    Item { program: ProgramId, key: Vec<u8> },
    /// Whatever links to one policy.
    Policy(PolicyId),
}

/// Whose something is, and the policy that says who else may change it now. It crosses in an `Open`, so
/// it may gain fields at its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Owned {
    /// The item's owner, who may always change it. Of a policy, the policy's.
    pub owner: Party,
    /// The policy that governs it now, which is another than the one asked for where that one handed
    /// its items over.
    pub policy: PolicyId,
    /// Whose that policy is.
    pub policy_owner: Party,
    pub name: String,
    pub write: Writers,
    pub retired: bool,
    /// Raised by any edit of the policy, or of a group it names.
    pub revision: u64,
    /// Those of the accounts asked about that may write it now: its owner, or let by the policy.
    pub lets: Vec<AccountNumber>,
}

/// What a program says of whose one key of its own is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Recorded {
    pub key: Vec<u8>,
    pub whose: Whose,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Whose {
    /// This party's, and `rule` says who else writes it. `kind` is what a person calls such a row.
    Of {
        owner: Party,
        kind: Option<String>,
        rule: Rule,
    } = 0,
    /// Whose the program's key here was until now: its record comes along, and that key has none.
    MovedFrom(Vec<u8>) = 1,
}

/// Who may write such a row beside its owner.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Rule {
    Open,
    OwnerOnly,
    /// The list the program knows as `at`, which is `by`'s: one policy for each such list.
    List {
        at: String,
        write: Writers,
        by: Party,
    },
}

/// Who may write one item from now on: said anew, or by who comes and who goes, so that what two people
/// change at the same moment both stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Letting {
    Whole(Writers) = 0,
    /// Whoever may now, less `remove`, plus `add`.
    Amended {
        add: Vec<Party>,
        remove: Vec<Party>,
    } = 1,
}

/// What a change of who may write answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Amended {
    pub not_listed: Vec<Party>,
}

impl crate::ask::GroupWith {
    /// Asks whether a group lists one account, which [`lists_any`] reads off the answer.
    pub fn listing(of: WhichGroup, account: AccountNumber) -> Self {
        Self {
            of,
            members: WhichMembers::These(vec![account]),
        }
    }
}

/// Whether a group that was asked for some of its accounts lists any of them.
pub fn lists_any(grouped: Option<Open<Grouped>>) -> bool {
    let grouped = grouped.and_then(|grouped| grouped.read());
    grouped.is_some_and(|grouped| !grouped.members.items.is_empty())
}
