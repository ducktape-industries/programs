//! What the view reads, as plain rows it draws: the reader's secrets, the asks for them (those
//! waiting for the reader, and this device's own), and one secret's label and whether the vault
//! keeps its value.
use secrets_contract::{AskState, PageRequest, To};
use serde::{Deserialize, Serialize};
use view::methods::HostRandom;
use view::prelude::*;

use crate::sealing;

pub(crate) const PAGE: u64 = 50;
pub(crate) const DEVICE: &str = "secrets.device";

fn first() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(PAGE),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Listed {
    pub(crate) name: String,
    pub(crate) label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Waiting {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) asker: Option<u64>,
    pub(crate) lost: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Here {
    Asked,
    Approved,
    Answered(Vec<u8>),
    Declined,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Mine {
    pub(crate) listed: Vec<Listed>,
    pub(crate) more: bool,
    pub(crate) waiting: Vec<Waiting>,
    pub(crate) here: Vec<(u64, String, Here)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Detail {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) kept: bool,
    pub(crate) taking: bool,
    pub(crate) untaken: Option<String>,
    pub(crate) access: (Option<u64>, Option<u64>, Option<u64>),
}

pub(crate) async fn device(host: &Host) -> Result<[u8; 32], Error> {
    if let Some(kept) = view::store::secret_get::<[u8; 32]>(host, DEVICE).await? {
        return Ok(kept);
    }
    let drawn = host.ask::<HostRandom>(32).await?;
    let made: [u8; 32] = drawn
        .try_into()
        .map_err(|_| Error::new("host_fault", "host.random answered another length"))?;
    view::store::secret_set(host, DEVICE, Some(&made)).await?;
    Ok(made)
}

fn waiting(open: Vec<secrets_contract::AskEntry>) -> Vec<Waiting> {
    let waits = |entry: secrets_contract::AskEntry| {
        let lost = entry.ask.state == AskState::WaitingValue;
        let owners = entry.ask.state == AskState::WaitingOwner;
        (lost | owners).then_some(Waiting {
            id: entry.id,
            name: entry.ask.name,
            asker: entry.ask.by,
            lost,
        })
    };
    open.into_iter().filter_map(waits).collect()
}

fn asked_here(asks: Vec<secrets_contract::AskEntry>, here: [u8; 32]) -> Vec<(u64, String, Here)> {
    let mut mine = Vec::new();
    for secrets_contract::AskEntry { id, ask } in asks {
        if ask.to != (To::Device { recipient: here }) {
            continue;
        }
        let state = match ask.state {
            AskState::Answered { sealed } => Here::Answered(sealed),
            AskState::Declined => Here::Declined,
            AskState::Failed { why } => Here::Failed(why),
            AskState::Admitted => Here::Approved,
            AskState::WaitingOwner | AskState::WaitingValue => Here::Asked,
        };
        mine.push((id, ask.name, state));
    }
    mine
}

pub(crate) async fn mine(host: Host, owner: Option<u64>) -> Result<Option<Mine>, Error> {
    let Some(owner) = owner else {
        return Ok(None);
    };
    let refs = host
        .query(secrets_contract::ask::Refs {
            owner,
            page: first(),
        })
        .await?;
    let open = host
        .query(secrets_contract::ask::OpenAsks {
            owner,
            page: first(),
        })
        .await?;
    let asks = host
        .query(secrets_contract::ask::Asks {
            owner,
            page: first(),
        })
        .await?;
    let here = sealing::recipient(&device(&host).await?);
    let listed = (refs.items.into_iter())
        .map(|row| Listed {
            name: row.name,
            label: row.secret.label,
        })
        .collect();
    Ok(Some(Mine {
        listed,
        more: refs.next.is_some(),
        waiting: waiting(open.items),
        here: asked_here(asks.items, here),
    }))
}

pub(crate) async fn detail(
    host: Host,
    owner: Option<u64>,
    name: Option<String>,
) -> Result<Option<Detail>, Error> {
    let (Some(owner), Some(name)) = (owner, name) else {
        return Ok(None);
    };
    let named = || name.clone();
    let Some(row) = host
        .query(secrets_contract::ask::Ref {
            owner,
            name: named(),
        })
        .await?
    else {
        return Ok(None);
    };
    let value = host
        .query(secrets_contract::ask::Value {
            owner,
            name: named(),
        })
        .await?;
    Ok(Some(Detail {
        name,
        label: row.label,
        kept: value.held.is_some(),
        taking: value.waiting.is_some(),
        untaken: value.untaken,
        access: (row.access.read, row.access.sign, row.access.inject),
    }))
}
