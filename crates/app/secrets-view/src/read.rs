//! What the view reads, as plain rows it draws: the reader's secrets, the asks for them (those
//! waiting for the reader, and this device's own), and one secret's value, uses and labels.
use secrets::{AskState, For, PageRequest, To};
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
    pub(crate) dest: Option<String>,
    pub(crate) lost: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Here {
    Asked,
    Answered(Vec<u8>),
    Declined,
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
    pub(crate) uses: Vec<(String, Option<[u8; 32]>)>,
    pub(crate) trusted: Vec<String>,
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

pub(crate) fn sorted(
    asks: Vec<secrets::AskEntry>,
    here: [u8; 32],
) -> (Vec<Waiting>, Vec<(u64, String, Here)>) {
    let mut waiting = Vec::new();
    let mut mine = Vec::new();
    for secrets::AskEntry { id, ask } in asks {
        let this_device = ask.to == (To::Device { recipient: here });
        if this_device {
            let state = match &ask.state {
                AskState::Answered { sealed } => Here::Answered(sealed.clone()),
                AskState::Declined => Here::Declined,
                AskState::Admitted | AskState::WaitingOwner | AskState::WaitingValue => Here::Asked,
            };
            mine.push((id, ask.name.clone(), state));
        }
        let lost = ask.state == AskState::WaitingValue;
        let open = lost | (ask.state == AskState::WaitingOwner);
        if !open {
            continue;
        }
        let (asker, dest) = match &ask.why {
            For::Inject { account, dest, .. } => (Some(*account), Some(dest.clone())),
            For::Deliver => (ask.by, None),
        };
        waiting.push(Waiting {
            id,
            name: ask.name,
            asker,
            dest,
            lost,
        });
    }
    (waiting, mine)
}

pub(crate) async fn mine(host: Host, owner: Option<u64>) -> Result<Option<Mine>, Error> {
    let Some(owner) = owner else {
        return Ok(None);
    };
    let refs = host
        .query(secrets::ask::Refs {
            owner,
            page: first(),
        })
        .await?;
    let asks = host
        .query(secrets::ask::Asks {
            owner,
            page: first(),
        })
        .await?;
    let here = sealing::recipient(&device(&host).await?);
    let (waiting, here) = sorted(asks.items, here);
    let listed = (refs.items.into_iter())
        .map(|row| Listed {
            name: row.name,
            label: row.secret.label,
        })
        .collect();
    Ok(Some(Mine {
        listed,
        more: refs.next.is_some(),
        waiting,
        here,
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
        .query(secrets::ask::Ref {
            owner,
            name: named(),
        })
        .await?
    else {
        return Ok(None);
    };
    let inject = host
        .query(secrets::ask::Inject {
            owner,
            name: named(),
        })
        .await?;
    let holder = host
        .query(secrets::ask::Holder {
            owner,
            name: named(),
        })
        .await?;
    let inject = inject.unwrap_or_default();
    Ok(Some(Detail {
        name,
        label: row.label,
        kept: holder.is_some(),
        uses: (inject.uses.into_iter())
            .map(|used| (used.dest, used.pin))
            .collect(),
        trusted: inject.trusted,
        access: (row.access.read, row.access.sign, row.access.inject),
    }))
}
