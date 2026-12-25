//! The changes to what the network runs that are decided and still to land, who made each, and the
//! vote that takes one back (README).
use std::collections::BTreeMap;

use programs_contract::{Change, Op, PageRequest, Pending};
use valset_contract::Motion;
use view::methods::ChainStatus;
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub changes: Vec<Pending>,
    names: BTreeMap<u64, String>,
    read_at: u64,
}

impl Schedule {
    pub fn by(&self, change: &Pending) -> String {
        let Some(account) = change.by else {
            return "The validators".to_owned();
        };
        let name = self.names.get(&account).cloned();
        name.unwrap_or_else(|| format!("Account {account}"))
    }

    pub fn next_block(&self) -> Option<u64> {
        let ahead = self.changes.iter().filter(|change| !self.is_due(change));
        ahead.map(|change| change.height).min()
    }

    pub fn is_due(&self, change: &Pending) -> bool {
        change.height <= self.read_at
    }

    pub fn change(&self, at: u64, program: &str) -> Option<&Pending> {
        let mut changes = self.changes.iter();
        changes.find(|change| (change.height, change.change.program()) == (at, program))
    }
}

pub fn words(change: &Change) -> String {
    let program = change.program();
    match change {
        Change::Set(_) => format!("New code for {program}"),
        Change::Publish { .. } => format!("{program} is added"),
        change => format!("{} {program}", change.verb()),
    }
}

pub fn takes_back(change: &Pending) -> Motion {
    schedule_view::vote(&Op::Cancel {
        height: change.height,
        program: change.change.program().to_owned(),
    })
}

pub async fn read(host: Host) -> Result<Schedule, Error> {
    let read_at = host.ask::<ChainStatus>(()).await?.height;
    let changes: Vec<Pending> = host
        .query_all(|after| programs_contract::ask::Scheduled {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    let mut names = BTreeMap::new();
    for number in changes.iter().filter_map(|change| change.by) {
        let profile = identity_contract::ask::Profile { number };
        if let Some(profile) = host.query(profile).await? {
            names.insert(number, profile.name);
        }
    }
    Ok(Schedule {
        changes,
        names,
        read_at,
    })
}
