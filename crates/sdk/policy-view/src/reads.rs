//! An owner's policies, read whole, and what the parties a policy names are called.
use std::collections::BTreeSet;

use futures::future::{join_all, try_join_all};
use ownership_role::{Party, Policy, PolicyId, WhichGroup, WhichMembers, ask};
use serde::{Deserialize, Serialize};
use view::accounts::Names;
use view::host::{Error, Host};

use crate::facts::parties;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Holdings {
    #[serde(with = "view::borsh_bytes")]
    pub owner: Party,
    #[serde(with = "view::borsh_bytes")]
    pub policies: Vec<Policy>,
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

    // Who may write the items on `policy`, said to its owner (`crate::writers`).
    pub fn writers(&self, policy: &Policy) -> String {
        crate::writers(&policy.write, &self.owner, Some(&self.owner), &self.names)
    }
}

pub async fn holdings(host: Host, owner: Party) -> Result<Holdings, Error> {
    let policies = host.query_all(|page| ask::Policies {
        owner: owner.clone(),
        page,
    });
    let policies = policies.await?;
    let others = policies.iter().flat_map(parties);
    let names = named(&host, others.filter(|party| *party != owner)).await?;
    Ok(Holdings {
        owner,
        policies,
        names,
    })
}

pub async fn named(host: &Host, parties: impl IntoIterator<Item = Party>) -> Result<Names, Error> {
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
        let asked = host.query(ask::GroupWith {
            of: WhichGroup::Number(group),
            members: WhichMembers::These(Vec::new()),
        });
        async move {
            let found = asked.await?.and_then(|found| found.read());
            Ok::<_, Error>((group, found.map(|found| found.name)))
        }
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
