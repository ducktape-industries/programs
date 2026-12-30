//! One owner's side of the ownership program, read whole: their policies, their open policy and
//! their defaults; what the parties a policy names are called; and how many items are on
//! one policy.
use std::collections::BTreeSet;

use futures::future::{join_all, try_join_all};
use ownership_contract::{PageRequest, Party, Policy, PolicyId, Scope, ScopeDefault};
use serde::{Deserialize, Serialize};
use view::accounts::Names;
use view::host::Error;
use view::prelude::*;

use crate::kind;
use crate::page::parties;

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
    #[serde(skip)]
    pub names: Names,
}

impl Holdings {
    pub fn scopes(&self) -> impl Iterator<Item = Scope> + '_ {
        let mut kinds: Vec<_> = crate::KINDS
            .iter()
            .map(|kind| kind.name.to_owned())
            .collect();
        for default in &self.defaults {
            let Scope::Kind(kind) = &default.scope else {
                continue;
            };
            if !kinds.contains(kind) {
                kinds.push(kind.clone());
            }
        }
        std::iter::once(Scope::Global)
            .chain(programs(&self.defaults).map(Scope::Program))
            .chain(kinds.into_iter().map(Scope::Kind))
    }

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

fn programs(defaults: &[ScopeDefault]) -> impl Iterator<Item = String> + '_ {
    let known = crate::PROGRAMS.iter().map(|id| (*id).to_owned());
    let extra = defaults.iter().filter_map(|default| match &default.scope {
        Scope::Program(id) if !crate::PROGRAMS.contains(&id.as_str()) => Some(id.clone()),
        _ => None,
    });
    known.chain(extra)
}

// `owner`'s side, read whole: every page of their policies and of their defaults.
pub async fn holdings(host: Host, owner: Party) -> Result<Holdings, Error> {
    read(host, owner, false).await
}

pub async fn with_scopes(host: Host, owner: Party) -> Result<Holdings, Error> {
    read(host, owner, true).await
}

async fn read(host: Host, owner: Party, scopes: bool) -> Result<Holdings, Error> {
    let policies = host.query_all(|page| ownership_contract::ask::Policies {
        owner: owner.clone(),
        page,
    });
    let open = host.query(ownership_contract::ask::Open {
        owner: owner.clone(),
    });
    let only_me = host.query(ownership_contract::ask::OnlyMe {
        owner: owner.clone(),
    });
    let defaults = host.query_all(|page| ownership_contract::ask::Defaults {
        owner: owner.clone(),
        page,
    });
    let (policies, open, only_me, defaults) =
        futures::try_join!(policies, open, only_me, defaults)?;
    let others = policies.iter().flat_map(parties).filter(|p| *p != owner);
    let names = match scopes {
        true => named(&host, others.chain(programs(&defaults).map(Party::Program))).await?,
        false => named(&host, others).await?,
    };
    Ok(Holdings {
        owner,
        open,
        only_me,
        policies,
        defaults,
        names,
    })
}

pub(crate) async fn named(
    host: &Host,
    parties: impl IntoIterator<Item = Party>,
) -> Result<Names, Error> {
    let (mut accounts, mut groups) = (BTreeSet::new(), BTreeSet::new());
    let mut programs = BTreeSet::new();
    for party in parties {
        match party {
            Party::Account(number) => accounts.insert(number),
            Party::Group(group) => groups.insert(group),
            Party::Program(id) => programs.insert(id),
            Party::Vote => false,
        };
    }
    let groups = groups.into_iter().map(|group| {
        let asked = host.query(ownership_contract::ask::Group { id: group });
        async move { Ok::<_, Error>((group, asked.await?.map(|found| found.name))) }
    });
    let accounts = view::accounts::named(host, accounts);
    let titles = programs
        .iter()
        .map(|id| view::schema::program_title(host, id));
    let people = async { futures::try_join!(accounts, try_join_all(groups)) };
    let (people, titles) = futures::join!(people, join_all(titles));
    let (mut names, groups) = people?;
    for (id, title) in programs.iter().zip(titles) {
        names.learn_program(id, title);
    }
    for (group, name) in groups {
        names.learn_group(group, name);
    }
    Ok(names)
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
            true => say!(counted_items, counted = self.counted),
            false => say!(count_of_items, count = self.counted),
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
