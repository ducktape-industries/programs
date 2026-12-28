//! What the view reads, as plain rows it draws: a page of the account's secrets and of those others
//! shared with it, who may open one, the asks waiting for the account, and what this device asked
//! for, opened with the key it keeps.
use approvals_contract::ask::Choice;
use futures::future::join_all;
use secrets_contract::{AskEntry, AskState, PageRequest, RefRow, To, ask, choice_key};
use view::host::Page;
use view::methods::HostRandom;
use view::prelude::*;

use crate::open::OpenSecret;
use crate::sealing;

pub(crate) const PAGE: u64 = 50;
pub(crate) const DEVICE: &str = "secrets.device";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Listed {
    pub(crate) owner: u64,
    pub(crate) name: String,
    pub(crate) label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) asker: Option<u64>,
    pub(crate) wants_value: bool,
    /// The request its owner answers it in, where approvals names one.
    pub(crate) request: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Here {
    WaitsForOwner,
    WaitsForValue,
    Approved,
    Answered(Vec<u8>),
    Declined,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AskedHere {
    pub(crate) id: u64,
    pub(crate) owner: u64,
    pub(crate) name: String,
    pub(crate) state: Here,
}

impl AskedHere {
    pub(crate) fn is_of(&self, open: &OpenSecret) -> bool {
        (self.owner == open.owner) & (self.name == open.name)
    }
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
        .map_err(|_| Error::new("host_fault", say!(host_random_answered_another_length)))?;
    view::store::secret_set(host, DEVICE, Some(&made)).await?;
    Ok(made)
}

fn row(row: RefRow) -> Listed {
    Listed {
        owner: row.owner,
        name: row.name,
        label: row.secret.label,
    }
}

pub(crate) async fn listed(
    host: Host,
    owner: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<Listed>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let refs = host.query(ask::Refs { owner, page }).await?;
    Ok((refs.items.into_iter().map(row).collect(), refs.next))
}

pub(crate) async fn shared(
    host: Host,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<Listed>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let shared = host.query(ask::Shared { account, page }).await?;
    Ok((shared.items.into_iter().map(row).collect(), shared.next))
}

pub(crate) async fn readers(host: Host, owner: u64, name: String) -> Result<Vec<u64>, Error> {
    let readers = host.query_all(|page| ask::OfferedTo {
        owner,
        name: name.clone(),
        page,
    });
    readers.await
}

fn waits(entry: AskEntry) -> Option<Waiting> {
    let wants_value = entry.ask.state == AskState::WaitingValue;
    let owners = entry.ask.state == AskState::WaitingOwner;
    (wants_value | owners).then_some(Waiting {
        id: entry.id,
        name: entry.ask.name,
        asker: entry.ask.by,
        wants_value,
        request: None,
    })
}

pub(crate) async fn waiting(host: Host, owner: u64) -> Result<Vec<Waiting>, Error> {
    let open = host.query_all(|page| ask::OpenAsks { owner, page });
    let mut waiting: Vec<Waiting> = open.await?.into_iter().filter_map(waits).collect();
    let requests = waiting.iter().map(|waiting| {
        host.query(Choice {
            program: secrets_contract::PROGRAM.to_owned(),
            key: choice_key(waiting.id),
        })
    });
    let requests = join_all(requests).await;
    for (waiting, request) in waiting.iter_mut().zip(requests) {
        waiting.request = request.unwrap_or_default();
    }
    Ok(waiting)
}

pub(crate) async fn here(host: Host, account: u64, key: Vec<u8>) -> Result<Vec<AskedHere>, Error> {
    let asks = host.query_all(|page| ask::AsksOf {
        key: key.clone(),
        page,
    });
    let asks = asks.await?;
    let Some(device) = kept(&host).await? else {
        return Ok(Vec::new());
    };
    let to = To::Device {
        recipient: sealing::recipient(&device),
    };
    let by = Some(account);
    let mine = (asks.into_iter()).filter(|entry| (entry.ask.by == by) & (entry.ask.to == to));
    let mine = mine.map(|AskEntry { id, ask }| AskedHere {
        id,
        owner: ask.owner,
        name: ask.name,
        state: match ask.state {
            AskState::Answered { sealed } => Here::Answered(sealed),
            AskState::Declined => Here::Declined,
            AskState::Failed { why } => Here::Failed(why),
            AskState::Admitted => Here::Approved,
            AskState::WaitingOwner => Here::WaitsForOwner,
            AskState::WaitingValue => Here::WaitsForValue,
        },
    });
    Ok(mine.collect())
}
