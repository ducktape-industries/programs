//! The seated key and who holds it, what ends with the account and which keys validate.
use abi::open::Open;
use identity_role::{Kind, Known, Nature, Reference, ask};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use store::PageRequest;
use validators_role::{Role, WhichComputers};
use view::host::malformed;
use view::prelude::*;

/// Who the seated key is.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub enum Seat {
    /// a key no account holds
    Bare(Key),
    Stopped(Stopped),
    Account(Account),
}

/// A key held by an agent that does not act: the agent, and why.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Stopped {
    pub key: Key,
    pub note: String,
    pub name: String,
    #[serde(default)]
    pub number: u64,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub number: u64,
    pub name: String,
    /// what identity says it is: a person, an agent, a program
    #[serde(with = "view::borsh_bytes")]
    pub kind: Kind,
    pub keys: Vec<Key>,
    pub agents: Vec<Managed>,
    /// the computers' accounts it manages, which are no agents of its
    #[serde(default)]
    pub computers: Vec<u64>,
    #[serde(with = "view::borsh_bytes")]
    pub avatar: Option<abi::BlobId>,
}

/// A managed program account that ends with the reader’s account.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Managed {
    pub number: u64,
}

/// What comes of this device's asking that a key of its account goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goes {
    /// It stays: the account's last key, or this device's is on another account.
    #[default]
    Never,
    Now,
    /// It is older than this device's, so another of the account's keys may have to ask for it too.
    MayWait,
}

impl Goes {
    fn of(removed: &identity_role::Key, held: &[identity_role::Key], mine: &[u8]) -> Self {
        let mine = held.iter().find(|held| held.key == mine);
        let Some(mine) = mine.filter(|_| held.len() > 1) else {
            return Self::Never;
        };
        let another_could_ask = held.len() > 2;
        match another_could_ask && removed.added_at < mine.added_at {
            true => Self::MayWait,
            false => Self::Now,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub label: Option<String>,
    pub key: Vec<u8>,
    pub validator: bool,
    #[serde(default)]
    pub goes: Goes,
    #[serde(default, with = "view::borsh_bytes")]
    pub scheme: Option<abi::Scheme>,
    #[serde(default)]
    pub added_at: Option<u64>,
}

/// Who the seated `signer` (hex) is: its account as the host resolved it
/// (`number`), with every key on it, or the key alone while it holds none.
pub(crate) async fn account(
    host: Host,
    signer: String,
    number: Option<u64>,
) -> Result<Option<Seat>, Error> {
    if signer.is_empty() {
        return Ok(None);
    }
    let key = design::unhex(&signer)
        .ok_or_else(|| malformed(say!(sessions_signer_is_not_hexadecimal).into()))?;
    let Some(number) = number else {
        // the host resolves no account for a suspended agent's key, which
        // identity still holds (and so refuses to create an account with)
        let held = held_by(&host, &key).await?;
        let validators = validating(&host, &[&key]).await?;
        let key = key_of(&validators, key, None, Goes::Never);
        return Ok(Some(match held {
            Some((agent, note)) => Seat::Stopped(Stopped {
                key,
                note: say!(this_key_belongs_to_name, name = agent.name, note),
                number: agent.number,
                name: agent.name,
            }),
            None => Seat::Bare(key),
        }));
    };
    let account = host.query(ask::Get { number });
    let (account, (agents, computers)) = futures::try_join!(account, managed(&host, number))?;
    let Some(account) = account else {
        return Ok(None);
    };
    let held = account.keys();
    let keys: Vec<&[u8]> = held.iter().map(|held| held.key.as_slice()).collect();
    let validators = validating(&host, &keys).await?;
    let keys = held
        .iter()
        .map(|held_key| {
            let goes = Goes::of(held_key, held, &key);
            key_of(&validators, held_key.key.clone(), Some(held_key), goes)
        })
        .collect();
    Ok(Some(Seat::Account(Account {
        number,
        kind: account.kind(),
        name: account.card.name,
        avatar: account.card.avatar,
        keys,
        agents,
        computers,
    })))
}

// The account holding `key` that does not act, by its name and why not
// (`design::note`); `None` for a key no account holds.
async fn held_by(host: &Host, key: &[u8]) -> Result<Option<(Known, &'static str)>, Error> {
    let are = vec![Reference::Key(key.to_vec())];
    let found = host.query(ask::Who { are }).await?;
    let holder = found.iter().flatten().find_map(Open::read);
    Ok(holder.and_then(|holder| {
        let note = design::note(&holder.kind()?)?;
        Some((holder, note))
    }))
}

/// Whether `account` still holds `key`, none where that can't be read.
pub(crate) async fn still_holds(host: &Host, account: u64, key: &[u8]) -> Option<bool> {
    let account = host.query(ask::Get { number: account }).await.ok()??;
    Some(account.holds(key))
}

async fn managed(host: &Host, manager: u64) -> Result<(Vec<Managed>, Vec<u64>), Error> {
    let mut agents = Vec::new();
    let mut computers = Vec::new();
    let known = host
        .query_all(|page| ask::Find {
            which: identity_role::Which::ManagedBy(manager),
            page,
        })
        .await?;
    for account in known
        .iter()
        .filter_map(Open::read)
        .filter(|account| !account.revoked())
    {
        let number = account.number;
        if matches!(account.nature(), Some(Nature::Node { .. })) {
            computers.push(number);
        } else if matches!(account.kind(), Some(Kind::Program { .. })) {
            agents.push(Managed { number });
        }
    }
    Ok((agents, computers))
}

async fn validating(host: &Host, keys: &[&[u8]]) -> Result<BTreeSet<Vec<u8>>, Error> {
    let these = keys.iter().map(|key| key.to_vec()).collect();
    let computers = validators_role::ask::Computers {
        of: WhichComputers::These(these),
        page: PageRequest::every(),
    };
    let computers = host.query(computers).await?;
    let computers = computers.items.iter().filter_map(Open::read);
    let validating = computers.filter(|computer| computer.role == Some(Role::Validator));
    Ok(validating.map(|computer| computer.key).collect())
}

fn key_of(
    validators: &BTreeSet<Vec<u8>>,
    key: Vec<u8>,
    held: Option<&identity_role::Key>,
    goes: Goes,
) -> Key {
    Key {
        label: held.and_then(|held| held.label.clone()),
        scheme: held.map(|held| held.scheme),
        added_at: held.map(|held| held.added_at),
        validator: validators.contains(&key),
        key,
        goes,
    }
}
