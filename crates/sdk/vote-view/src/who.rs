//! A validator as a person knows it: its account's name, who manages that account, and whose answer a
//! vote for it waits on (README).
use identity_contract::{Face, Kind};
use serde::{Deserialize, Serialize};
use valset_contract::voters::votes_as;
use view::accounts::{Principal, named};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    pub name: String,
    pub manager: Option<String>,
    /// The account that votes for it: its manager's, or its own where nobody manages it. None where it is on
    /// no account, or on one that is stopped.
    pub votes_by: Option<u64>,
}

impl Who {
    pub fn in_full(&self) -> String {
        match &self.manager {
            Some(manager) => format!("{} ({manager})", self.name),
            None => self.name.clone(),
        }
    }

    pub fn owner(&self) -> &str {
        self.manager.as_deref().unwrap_or(say!(its_owner))
    }

    pub fn person(&self) -> &str {
        self.manager.as_deref().unwrap_or(&self.name)
    }
}

pub async fn name(host: &Host, number: u64) -> Result<String, Error> {
    let names = named(host, [number]).await?;
    let name = names.name(&Principal::Account(number));
    Ok(name.map_or_else(|| say!(account_number, number), str::to_owned))
}

pub async fn read(host: &Host, key: &[u8]) -> Result<Who, Error> {
    let of_key = identity_contract::ask::OfKey { key: key.to_vec() };
    let number = match host.query(of_key).await {
        Ok(number) => number,
        Err(refused) if refused.code == abi::reason::UNAUTHORIZED => None,
        Err(refused) => return Err(refused),
    };
    let names = named(host, number).await?;
    let Some(face) = names.faces().next() else {
        return Ok(Who {
            name: design::short_hex(&abi::hex(key)),
            manager: None,
            votes_by: number,
        });
    };
    let manager = match face.kind {
        Kind::Program { manager, .. } => Some(manager),
        _ => None,
    };
    let managed_by = named(host, manager).await?;
    Ok(Who {
        name: face.called(),
        manager: managed_by.faces().next().map(Face::called),
        votes_by: votes_as(face.number, &face.kind),
    })
}
