//! A validator as a person knows it: its account's name, and who manages that account.
use identity_contract::Kind;
use serde::{Deserialize, Serialize};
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
        self.manager.as_deref().unwrap_or("its owner")
    }

    pub fn person(&self) -> &str {
        self.manager.as_deref().unwrap_or(&self.name)
    }
}

pub async fn name(host: &Host, number: u64) -> Result<String, Error> {
    let profile = identity_contract::ask::Profile { number };
    let profile = host.query(profile).await?;
    Ok(profile.map_or_else(|| format!("account {number}"), |profile| profile.name))
}

pub async fn read(host: &Host, key: &[u8]) -> Result<Who, Error> {
    let of_key = identity_contract::ask::OfKey { key: key.to_vec() };
    let number = match host.query(of_key).await {
        Ok(number) => number,
        Err(refused) if refused.code == abi::reason::UNAUTHORIZED => None,
        Err(refused) => return Err(refused),
    };
    let profile = match number {
        Some(number) => {
            host.query(identity_contract::ask::Profile { number })
                .await?
        }
        None => None,
    };
    let Some(profile) = profile else {
        return Ok(Who {
            name: design::short_hex(&abi::hex(key)),
            manager: None,
        });
    };
    let manager = match profile.kind {
        Kind::Program { manager, .. } => {
            let manager = identity_contract::ask::Profile { number: manager };
            host.query(manager).await?
        }
        _ => None,
    };
    Ok(Who {
        name: profile.name,
        manager: manager.map(|manager| manager.name),
    })
}
