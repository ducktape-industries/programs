//! Typed reads: who the seated key is and whom each of its agents answers (the identity role), the
//! account a typed name or number is, and whether each of its keys validates (the validators role).
//! Rows keep what the programs said; they are worded only when drawn.
use abi::open::Open;
use identity_role::{
    Kind, Known, Nature, Ownership, Party, Reference, Script, Standing, Which, ask,
};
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
    pub agents: Vec<Agent>,
    /// the computers' accounts it manages, which are no agents of its
    #[serde(default)]
    pub computers: Vec<u64>,
    #[serde(with = "view::borsh_bytes")]
    pub avatar: Option<abi::BlobId>,
}

/// An agent the account manages.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub number: u64,
    pub name: String,
    pub keys: usize,
    /// what identity says it is: always `Kind::Program` (checked on read)
    #[serde(with = "view::borsh_bytes")]
    pub kind: Kind,
    #[serde(with = "view::borsh_bytes")]
    pub ownership: Ownership,
    #[serde(default)]
    pub is_run_here: bool,
    #[serde(with = "view::borsh_bytes")]
    pub avatar: Option<abi::BlobId>,
}

impl Agent {
    pub fn standing(&self) -> Standing {
        match self.kind {
            Kind::Program { standing, .. } => standing,
            Kind::User | Kind::System(_) | Kind::Foreign { .. } => Standing::Active,
        }
    }

    /// What its manager can do to its standing short of revoking it: a
    /// suspended agent resumes, any other is suspended.
    pub fn toggle(&self) -> Deed {
        match self.standing() {
            Standing::Suspended => Deed::Resume,
            Standing::Active | Standing::Revoked => Deed::Suspend,
        }
    }

    pub fn script(&self) -> Option<&Script> {
        match &self.kind {
            Kind::Program { script, .. } => script.as_ref(),
            Kind::User | Kind::System(_) | Kind::Foreign { .. } => None,
        }
    }

    pub fn run_here(&self) -> Option<&Script> {
        self.script().filter(|_| self.is_run_here)
    }
}

/// What a manager does to whether an agent acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Suspend,
    Resume,
    Revoke,
}

impl Deed {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Suspend => "suspend",
            Self::Resume => "resume",
            Self::Revoke => "revoke",
        }
    }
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

/// Every agent `manager` manages, and the accounts of the computers they manage.
async fn managed(host: &Host, manager: u64) -> Result<(Vec<Agent>, Vec<u64>), Error> {
    let mut managed = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let which = Which::ManagedBy(manager);
        let found = host.query(ask::Find { which, page }).await?.accounts;
        managed.extend(found.items.iter().filter_map(Open::read));
        after = found.next;
        if after.is_none() {
            break;
        }
    }
    let standing = managed.into_iter().filter(|account| !account.revoked());
    let is_a_computer = |account: &Known| matches!(account.nature(), Some(Nature::Node { .. }));
    let (computers, listed): (Vec<_>, Vec<_>) = standing.partition(is_a_computer);
    let computers = computers.iter().map(|computer| computer.number).collect();
    let runs_agents = host.seated(agents_trait::NAME).await?;
    let mut names = view::renamed::Names::default();
    let mut agents = Vec::new();
    for agent in listed {
        let Some(kind @ Kind::Program { .. }) = agent.kind() else {
            continue;
        };
        let script = match &kind {
            Kind::Program { script, .. } => script.as_ref(),
            _ => None,
        };
        let is_run_here = match script.zip(runs_agents.as_deref()) {
            Some((script, runs_agents)) => names.same(host, &script.calls, runs_agents).await?,
            None => false,
        };
        agents.push(Agent {
            number: agent.number,
            keys: agent.keys as usize,
            name: agent.name,
            avatar: agent.avatar,
            kind,
            ownership: agent.answers.unwrap_or(Ownership::Anyone),
            is_run_here,
        });
    }
    Ok((agents, computers))
}

pub(crate) enum Found {
    Party(Party),
    Nobody,
    Several,
}

pub(crate) async fn find(host: Host, typed: String) -> Result<Found, Error> {
    use ownership_role::Party as Owner;
    use policy_view::item::Found as Named;
    Ok(match policy_view::item::find(host, typed).await? {
        Named::Party(Owner::Account(number), _) => Found::Party(Party::Account(number)),
        Named::Party(Owner::Program(program), _) => Found::Party(Party::Program(program)),
        Named::Party(Owner::Group(_) | Owner::Vote, _) | Named::Nobody => Found::Nobody,
        Named::Several => Found::Several,
    })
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
