//! One owner's side of the ownership program, read whole: their policies, their open policy and
//! their defaults, with the names of every account those policies list; and how many items are on
//! one policy.
use std::collections::BTreeSet;

use ownership_contract::{PageRequest, Party, Policy, PolicyId, Scope, ScopeDefault, Writers};
use serde::{Deserialize, Serialize};
use view::accounts::Names;
use view::host::Error;
use view::prelude::*;

use crate::kind;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Holdings {
    #[serde(with = "view::borsh_bytes")]
    pub owner: Party,
    // the owner's open policy, once ownership made it (the first item that needs it does)
    pub open: Option<PolicyId>,
    pub only_me: Option<PolicyId>,
    #[serde(with = "view::borsh_bytes")]
    pub policies: Vec<Policy>,
    #[serde(with = "view::borsh_bytes")]
    pub defaults: Vec<ScopeDefault>,
    // every account a policy lists, by its number
    #[serde(skip)]
    pub names: Names,
}

impl Holdings {
    pub fn policy(&self, id: PolicyId) -> Option<&Policy> {
        self.policies.iter().find(|policy| policy.id == id)
    }

    // The policies an item can be linked to and a default can name: every one not removed.
    pub fn live(&self) -> impl Iterator<Item = &Policy> {
        self.policies.iter().filter(|policy| !policy.retired)
    }

    // What new items in `scope` use by the owner's own choice there.
    pub fn default_of(&self, scope: &Scope) -> Option<PolicyId> {
        self.defaults
            .iter()
            .find(|default| default.scope == *scope)
            .map(|default| default.policy)
    }

    pub fn inherited(&self, scope: &Scope) -> Option<PolicyId> {
        let wider: Vec<Scope> = match scope {
            Scope::Kind(name) => kind(name)
                .map(|kind| Scope::Program(kind.program.to_owned()))
                .into_iter()
                .chain([Scope::Global])
                .collect(),
            Scope::Program(_) => vec![Scope::Global],
            Scope::Global => Vec::new(),
        };
        wider
            .iter()
            .find_map(|scope| self.default_of(scope))
            .or(self.only_me)
    }

    // Who may write the items on `policy`, said to its owner (`crate::writers`).
    pub fn writers(&self, policy: &Policy) -> String {
        crate::writers(&policy.write, &self.owner, Some(&self.owner), &self.names)
    }
}

// `owner`'s side, read whole: every page of their policies and of their defaults.
pub async fn holdings(host: Host, owner: Party) -> Result<Holdings, Error> {
    let policies = host
        .query_all(|after| ownership_contract::ask::Policies {
            owner: owner.clone(),
            page: page(after),
        })
        .await?;
    let open = host
        .query(ownership_contract::ask::Open {
            owner: owner.clone(),
        })
        .await?;
    let only_me = host
        .query(ownership_contract::ask::OnlyMe {
            owner: owner.clone(),
        })
        .await?;
    let defaults = host
        .query_all(|after| ownership_contract::ask::Defaults {
            owner: owner.clone(),
            page: page(after),
        })
        .await?;
    let names = view::accounts::named(&host, listed_accounts_once(&policies)).await?;
    Ok(Holdings {
        owner,
        open,
        only_me,
        policies,
        defaults,
        names,
    })
}

/// How many items are on a policy, counted no further than one page of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Items {
    pub counted: usize,
    pub more: bool,
}

impl Items {
    pub fn said(&self) -> String {
        match self.more {
            true => format!("{}+ items", self.counted),
            false => design::plural(self.counted as u64, "item", "items"),
        }
    }
}

pub async fn items(host: Host, id: PolicyId) -> Result<Items, Error> {
    let linked = host
        .query(ownership_contract::ask::Linked {
            policy: id,
            page: PageRequest::first(store::LISTED),
        })
        .await?;
    Ok(Items {
        counted: linked.items.len(),
        more: linked.next.is_some(),
    })
}

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        ..PageRequest::every()
    }
}

fn listed_accounts_once(policies: &[Policy]) -> BTreeSet<u64> {
    let mut numbers = BTreeSet::new();
    for policy in policies {
        if let Writers::Listed(parties) = &policy.write {
            numbers.extend(parties.iter().filter_map(|party| match party {
                Party::Account(number) => Some(*number),
                Party::Program(_) | Party::Group(_) | Party::Vote => None,
            }));
        }
    }
    numbers
}
