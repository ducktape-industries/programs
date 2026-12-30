//! A validator as a person knows it: its account's name, and who manages that account (README).
use identity_role::{Kind, Known, Reference, ask};
use serde::{Deserialize, Serialize};
use view::accounts::{Names, Principal, named};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    pub name: String,
    pub manager: Option<String>,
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
    Ok(called(&named(host, [number]).await?, number))
}

pub(crate) fn called(names: &Names, number: u64) -> String {
    let name = names.name(&Principal::Account(number));
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

fn manager(known: &Known) -> Option<u64> {
    match known.kind()? {
        Kind::Program { manager, .. } => Some(manager),
        _ => None,
    }
}

/// Each of the validators `keys` names, in their order: one whose account the reader may not know, or
/// that is on none, by its key.
pub async fn read_all(host: &Host, keys: &[Vec<u8>]) -> Result<Vec<Who>, Error> {
    let are = keys.iter().cloned().map(Reference::Key).collect();
    let known = match host.query(ask::Who { are }).await {
        Err(refused) if refused.code == abi::reason::UNAUTHORIZED => Vec::new(),
        answer => answer?,
    };
    let known = known.into_iter().map(|known| known?.read());
    let known: Vec<Option<Known>> = known.collect();
    let managers = known.iter().flatten().filter_map(manager);
    let managers = named(host, managers).await?;
    let who = |(at, key): (usize, &Vec<u8>)| match known.get(at) {
        Some(Some(known)) => Who {
            name: known.called(),
            manager: manager(known).map(|manager| called(&managers, manager)),
        },
        Some(None) | None => Who {
            name: design::short_hex(&abi::hex(key)),
            manager: None,
        },
    };
    Ok(keys.iter().enumerate().map(who).collect())
}

pub async fn read(host: &Host, key: &[u8]) -> Result<Who, Error> {
    let name = design::short_hex(&abi::hex(key));
    let mut read = read_all(host, &[key.to_vec()]).await?;
    let manager = None;
    Ok(read.pop().unwrap_or(Who { name, manager }))
}
