//! Typed reads of valset, folded into one row per key; who operates each
//! node, as identity says; and what the vote needs of the programs role, with
//! the names of the accounts it shows.
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use identity_contract::{Account, Control, Life};
use programs_contract::Entry;
use serde::{Deserialize, Serialize};
use valset_contract::{Membership, Motion, PageRequest, Role, ask};
use view::host::all_pages;
use view::methods::ProgramDescribe;
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub key: Vec<u8>,
    pub address: Option<String>,
    pub validator: bool,
    pub seat: Option<u32>,
    /// "operated by <manager> (<agent>)" for a key on an agent, or why
    /// identity would not say
    pub operator: Option<String>,
}

impl Node {
    /// Its address, or the dash where valset holds none.
    pub fn shown_address(&self) -> &str {
        self.address.as_deref().unwrap_or(crate::words::NO_VALUE)
    }
}

/// The consensus keys and the memberships, as one list: validators in seat
/// order, then residents in the order valset keeps them. Each key once.
pub fn fold(validators: &[Vec<u8>], members: Vec<Membership>) -> Vec<Node> {
    let seat = |key: &[u8]| {
        validators
            .iter()
            .position(|seated| seated == key)
            .map(|at| at as u32)
    };
    let mut nodes: Vec<Node> = Vec::with_capacity(members.len());
    for member in members {
        if nodes.iter().any(|node| node.key == member.key) {
            continue;
        }
        nodes.push(Node {
            seat: seat(&member.key),
            validator: member.role == Role::Validator,
            key: member.key,
            address: member.address,
            operator: None,
        });
    }
    for key in validators {
        if !nodes.iter().any(|node| &node.key == key) {
            nodes.push(Node {
                key: key.clone(),
                address: None,
                validator: true,
                seat: seat(key),
                operator: None,
            });
        }
    }
    nodes.sort_by_key(|node| (!node.validator, node.seat.unwrap_or(u32::MAX)));
    nodes
}

pub(crate) async fn nodes(host: Host) -> Result<Vec<Node>, Error> {
    let validators = host.query(ask::Validators).await?;
    let members = host
        .query_all(|after| ask::Memberships {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    let mut nodes = fold(&validators, members);
    let read = accounts(&host).await;
    for node in &mut nodes {
        node.operator = match &read {
            Ok(accounts) => operator(accounts, &node.key),
            Err(refusal) => Some(format!(
                "operator unreadable: {}",
                design::sentence(refusal)
            )),
        };
    }
    Ok(nodes)
}

// every account with the keys that act as it, in one paged read
async fn accounts(host: &Host) -> Result<Vec<Account>, Error> {
    host.query_all(|after| identity_contract::ask::List {
        page: identity_contract::PageRequest {
            after,
            ..identity_contract::PageRequest::every()
        },
    })
    .await
}

// "operated by <manager> (<agent>)" for a key an acting agent holds; a suspended or revoked
// account operates nothing, as identity's `OfKey` refuses it
fn operator(accounts: &[Account], key: &[u8]) -> Option<String> {
    let agent = accounts.iter().find(|account| account.holds(key))?;
    let Control::Program {
        manager,
        life: Life::Active { .. },
        ..
    } = &agent.control
    else {
        return None;
    };
    let manager = accounts
        .iter()
        .find(|account| account.number == *manager)
        .map_or_else(
            || format!("account {manager}"),
            |account| account.card.name.clone(),
        );
    Some(format!("operated by {manager} ({})", agent.card.name))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Motions {
    pub(crate) needed: u64,
    pub(crate) waiting: Vec<Waiting>,
    /// each waiting op for a role, as the program bound to the role says it
    pub(crate) said: BTreeMap<(String, Vec<u8>), String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) motion: Option<Motion>,
    pub(crate) voters: Vec<Vec<u8>>,
}

pub(crate) type Names = BTreeMap<u64, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Schedule {
    pub(crate) height: u64,
    pub(crate) changes: Vec<programs_contract::Pending>,
    pub(crate) names: Names,
}

// the names of `numbers`, from one read of the accounts when there are any
async fn names(host: &Host, numbers: impl IntoIterator<Item = u64>) -> Result<Names, Error> {
    let wanted: BTreeSet<u64> = numbers.into_iter().collect();
    if wanted.is_empty() {
        return Ok(Names::new());
    }
    let named = accounts(host).await?.into_iter();
    let named = named.filter(|account| wanted.contains(&account.number));
    Ok(named
        .map(|account| (account.number, account.card.name))
        .collect())
}

pub(crate) async fn name(host: Host, number: u64) -> Result<Option<String>, Error> {
    let profile = host
        .query(identity_contract::ask::Profile { number })
        .await?;
    Ok(profile.map(|profile| profile.name))
}

pub(crate) async fn voices(host: Host, key: Vec<u8>) -> Result<Vec<Vec<u8>>, Error> {
    host.query(ask::Voices { key }).await
}

pub(crate) async fn motions(host: Host) -> Result<Motions, Error> {
    let (needed, page) = host
        .query(ask::Waiting {
            page: PageRequest::every(),
        })
        .await?;
    let rows = page.items.iter().filter_map(|row| row.read());
    let waiting = rows.map(|row| Waiting {
        motion: row.motion.read(),
        voters: row.voters,
    });
    let waiting: Vec<_> = waiting.collect();
    let ops = waiting.iter().filter_map(|row| match &row.motion {
        Some(Motion::Role { role, op }) => Some((role, op)),
        _ => None,
    });
    let ops: Vec<_> = ops.collect();
    let roles = match ops.is_empty() {
        true => abi::Roles::default(),
        false => host.query(programs_contract::ask::Roles).await?,
    };
    let mut said = BTreeMap::new();
    for (role, op) in ops {
        let Some(program) = roles.get(role) else {
            continue;
        };
        let asked = host.ask::<ProgramDescribe>((program.clone(), op.clone()));
        if let Some(carried) = asked.await.ok().flatten() {
            said.insert((role.clone(), op.clone()), crate::words::carried(&carried));
        }
    }
    Ok(Motions {
        needed,
        waiting,
        said,
    })
}

pub(crate) async fn roster(host: Host) -> Result<Vec<Entry>, Error> {
    let (height, _) = host
        .query(programs_contract::ask::Program(
            programs_contract::PROGRAM.into(),
        ))
        .await?;
    host.query(programs_contract::ask::At(height)).await
}

pub(crate) async fn scheduled(host: Host) -> Result<Schedule, Error> {
    let height = Cell::new(0);
    let changes: Vec<programs_contract::Pending> = all_pages(|after| {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let asked = host.query(programs_contract::ask::Scheduled { page });
        let height = &height;
        async move {
            let page = asked.await?;
            height.set(page.height);
            Ok((page.items, page.next))
        }
    })
    .await?;
    let names = names(&host, changes.iter().filter_map(|change| change.by)).await?;
    Ok(Schedule {
        height: height.get(),
        changes,
        names,
    })
}
