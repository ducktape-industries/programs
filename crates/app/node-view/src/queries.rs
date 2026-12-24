//! Typed reads of valset, folded into one row per key; and what the vote needs of the programs
//! role.
use std::cell::Cell;
use std::collections::BTreeMap;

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
        });
    }
    for key in validators {
        if !nodes.iter().any(|node| &node.key == key) {
            nodes.push(Node {
                key: key.clone(),
                address: None,
                validator: true,
                seat: seat(key),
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
    Ok(fold(&validators, members))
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Schedule {
    pub(crate) height: u64,
    pub(crate) changes: Vec<programs_contract::Pending>,
}

pub(crate) async fn voices(host: Host, key: Vec<u8>) -> Result<Vec<Vec<u8>>, Error> {
    host.query(ask::Voices { key }).await
}

pub(crate) async fn motions(host: Host) -> Result<Motions, Error> {
    let mut waiting = Vec::new();
    let mut after = None;
    let needed = loop {
        let list = PageRequest {
            after,
            ..PageRequest::every()
        };
        let (needed, page) = host.query(ask::Waiting { page: list }).await?;
        let rows = page.items.iter().filter_map(|row| row.read());
        waiting.extend(rows.map(|row| Waiting {
            motion: row.motion.read(),
            voters: row.voters,
        }));
        after = page.next;
        if after.is_none() {
            break needed;
        }
    };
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
    Ok(Schedule {
        height: height.get(),
        changes,
    })
}
