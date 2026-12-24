//! What the view reads, as plain rows it draws: a page of the reader's secrets, the asks waiting for
//! the reader, and what this device asked for, opened with the key it keeps.
use secrets_contract::{AskEntry, AskState, PageRequest, To, ask};
use view::host::Page;
use view::methods::HostRandom;
use view::prelude::*;

use crate::sealing;

pub(crate) const PAGE: u64 = 50;
pub(crate) const DEVICE: &str = "secrets.device";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Listed {
    pub(crate) name: String,
    pub(crate) label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) asker: Option<u64>,
    pub(crate) lost: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Here {
    Asked,
    Approved,
    Answered(Vec<u8>),
    Declined,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AskedHere {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) state: Here,
}

async fn kept(host: &Host) -> Result<Option<[u8; 32]>, Error> {
    view::store::secret_get::<[u8; 32]>(host, DEVICE).await
}

pub(crate) async fn device(host: &Host) -> Result<[u8; 32], Error> {
    if let Some(kept) = kept(host).await? {
        return Ok(kept);
    }
    let drawn = host.ask::<HostRandom>(32).await?;
    let made: [u8; 32] = drawn
        .try_into()
        .map_err(|_| Error::new("host_fault", "host.random answered another length"))?;
    view::store::secret_set(host, DEVICE, Some(&made)).await?;
    Ok(made)
}

pub(crate) async fn listed(
    host: Host,
    owner: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<Listed>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let refs = host.query(ask::Refs { owner, page }).await?;
    let listed = (refs.items.into_iter())
        .map(|row| Listed {
            name: row.name,
            label: row.secret.label,
        })
        .collect();
    Ok((listed, refs.next))
}

fn waits(entry: AskEntry) -> Option<Waiting> {
    let lost = entry.ask.state == AskState::WaitingValue;
    let owners = entry.ask.state == AskState::WaitingOwner;
    (lost | owners).then_some(Waiting {
        id: entry.id,
        name: entry.ask.name,
        asker: entry.ask.by,
        lost,
    })
}

pub(crate) async fn waiting(host: Host, owner: u64) -> Result<Vec<Waiting>, Error> {
    let open = host.query_all(|after| ask::OpenAsks {
        owner,
        page: PageRequest::resume(after, PAGE),
    });
    Ok(open.await?.into_iter().filter_map(waits).collect())
}

pub(crate) async fn here(host: Host, owner: u64, key: Vec<u8>) -> Result<Vec<AskedHere>, Error> {
    let asks = host.query_all(|after| ask::AsksOf {
        key: key.clone(),
        page: PageRequest::resume(after, PAGE),
    });
    let asks = asks.await?;
    let Some(device) = kept(&host).await? else {
        return Ok(Vec::new());
    };
    let to = To::Device {
        recipient: sealing::recipient(&device),
    };
    let mine = (asks.into_iter()).filter(|entry| entry.ask.owner == owner && entry.ask.to == to);
    let mine = mine.map(|AskEntry { id, ask }| AskedHere {
        id,
        name: ask.name,
        state: match ask.state {
            AskState::Answered { sealed } => Here::Answered(sealed),
            AskState::Declined => Here::Declined,
            AskState::Failed { why } => Here::Failed(why),
            AskState::Admitted => Here::Approved,
            AskState::WaitingOwner | AskState::WaitingValue => Here::Asked,
        },
    });
    Ok(mine.collect())
}
