//! The ownership role for a native test: groups and who is in each, one of which owns the network, and
//! whose each item is, answered as whoever fills the role answers any asker.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use program::Error;
use store::{PageResponse, PageRows};

use crate::{
    GroupId, Grouped, Of, Owned, Party, Policy, PolicyId, Query, Reply, WhichGroup, WhichMembers,
    Writers,
};

/// The group that `Owns::network_of` makes.
pub const NETWORK_OWNERS: GroupId = 1;

/// Who owns what, for a host with no ownership program seated.
#[derive(Clone, Default)]
pub struct Owns {
    pub owners: Option<GroupId>,
    pub groups: BTreeMap<GroupId, BTreeSet<AccountNumber>>,
    pub items: BTreeMap<(ProgramId, Vec<u8>), Owned>,
}

impl Owns {
    /// A network these accounts own.
    pub fn network_of(members: impl IntoIterator<Item = AccountNumber>) -> Owns {
        Owns {
            owners: Some(NETWORK_OWNERS),
            groups: BTreeMap::from([(NETWORK_OWNERS, members.into_iter().collect())]),
            items: BTreeMap::new(),
        }
    }

    pub fn answer(&self, query: &Query) -> Reply {
        match query {
            Query::Policies { owner, .. } => Reply::Policies(in_one_page(self.policies(owner))),
            Query::GroupWith { of, members } => {
                Reply::GroupWith(self.grouped(of, members).as_ref().map(Open::of))
            }
            Query::Rule { of, lets } => {
                let owned = match of {
                    Of::Item { program, key } => {
                        self.items.get(&(program.clone(), key.clone())).cloned()
                    }
                    Of::Policy(id) => self.governed_by(*id),
                };
                let told = owned.map(|owned| Owned {
                    lets: self.let_in(&owned, lets),
                    ..owned
                });
                Reply::Rule(told.as_ref().map(Open::of))
            }
        }
    }

    /// The same for a program's sibling, which is asked in bytes.
    pub fn answered(&self, request: &[u8]) -> Result<Vec<u8>, Error> {
        let query = abi::decode(request).map_err(program::kernel::error_from)?;
        Ok(abi::encode(&self.answer(&query)))
    }

    fn is_in(&self, group: GroupId, account: AccountNumber) -> bool {
        let members = self.groups.get(&group);
        members.is_some_and(|members| members.contains(&account))
    }

    fn acts_for(&self, party: &Party, account: AccountNumber) -> bool {
        match party {
            Party::Account(number) => *number == account,
            Party::Group(group) => self.is_in(*group, account),
            Party::Program(_) | Party::Vote => false,
        }
    }

    fn governed_by(&self, policy: PolicyId) -> Option<Owned> {
        let linked = self.items.values().find(|owned| owned.policy == policy)?;
        Some(Owned {
            owner: linked.policy_owner.clone(),
            ..linked.clone()
        })
    }

    fn grouped(&self, of: &WhichGroup, members: &WhichMembers) -> Option<Grouped> {
        let id = match of {
            WhichGroup::Owners => self.owners?,
            WhichGroup::Number(id) => *id,
        };
        let listed = self.groups.get(&id)?;
        let items = match members {
            WhichMembers::All(_) => listed.iter().copied().collect(),
            WhichMembers::These(accounts) => {
                let theirs = accounts.iter().filter(|account| listed.contains(account));
                theirs.copied().collect()
            }
        };
        Some(Grouped {
            id,
            name: format!("group {id}"),
            manager: Party::Group(id),
            members: PageRows { items, next: None },
        })
    }

    fn let_in(&self, owned: &Owned, accounts: &[AccountNumber]) -> Vec<AccountNumber> {
        let may = |account: &AccountNumber| {
            let is_listed = match &owned.write {
                Writers::Anyone => true,
                Writers::Owner => false,
                Writers::Listed(parties) => {
                    parties.iter().any(|party| self.acts_for(party, *account))
                }
            };
            is_listed || self.acts_for(&owned.owner, *account)
        };
        accounts.iter().copied().filter(may).collect()
    }

    fn policies(&self, owner: &Party) -> Vec<Policy> {
        let theirs = self.items.values();
        let theirs = theirs.filter(|owned| owned.policy_owner == *owner);
        let policies = theirs.map(|owned| {
            let policy = Policy {
                id: owned.policy,
                owner: owned.policy_owner.clone(),
                name: owned.name.clone(),
                write: owned.write.clone(),
                retired: owned.retired,
                switched_to: None,
            };
            (owned.policy, policy)
        });
        let by_number: BTreeMap<PolicyId, Policy> = policies.collect();
        by_number.into_values().collect()
    }
}

fn in_one_page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 0,
        items,
        next: None,
    }
}
