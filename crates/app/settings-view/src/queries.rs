//! Typed reads: who the seated key is and whom each of its agents answers (identity), the
//! account a typed name or number is, and whether each of its keys validates (valset). Rows keep
//! what the programs said; they are worded only when drawn.
use futures::future::try_join_all;
use identity_contract::view::Removal;
use identity_contract::{
    Kind, Ownership, Party, Reference, RemovalAgreement, Script, Sort, Standing,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
    #[serde(default, with = "view::borsh_bytes")]
    pub agreements: Vec<RemovalAgreement>,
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
    /// suspended agent resumes, any other is suspended. The control's slug,
    /// its word, and the op it sends.
    pub fn standing_toggle(&self) -> (&'static str, &'static str, identity_contract::Op) {
        let account = self.number;
        match self.standing() {
            Standing::Suspended => (
                "resume",
                say!(resume),
                identity_contract::Op::Resume { account },
            ),
            Standing::Active | Standing::Revoked => (
                "suspend",
                say!(suspend),
                identity_contract::Op::Suspend { account },
            ),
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

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub label: Option<String>,
    pub key: Vec<u8>,
    pub validator: bool,
    #[serde(default, with = "view::borsh_bytes")]
    pub scheme: Option<abi::Scheme>,
    #[serde(default)]
    pub added_at: Option<u64>,
}

impl Key {
    fn held(&self) -> Option<identity_contract::Key> {
        Some(identity_contract::Key {
            scheme: self.scheme?,
            key: self.key.clone(),
            label: self.label.clone(),
            added_at: self.added_at?,
        })
    }

    pub(crate) fn is_a_passkey(&self) -> bool {
        let label = self.label.as_deref();
        (self.scheme).is_some_and(|scheme| identity_contract::is_a_passkey(scheme, label))
    }
}

impl Account {
    /// What Remove does to a key of it, signed by `signer`, a guard where it has `guards`.
    pub(crate) fn removal(
        &self,
        guards: &[identity_contract::Key],
        signer: &[u8],
        removed: &Key,
    ) -> Removal {
        let keys: Vec<identity_contract::Key> = self.keys.iter().filter_map(Key::held).collect();
        removed.held().map_or(Removal::Kept, |removed| {
            identity_contract::view::removal(&keys, guards, &self.agreements, signer, &removed)
        })
    }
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
        let key = key_of(&validators, key, None);
        return Ok(Some(match held {
            Some((agent, note)) => Seat::Stopped(Stopped {
                key,
                note: say!(this_key_belongs_to_name, name = agent.card.name, note),
                number: agent.number,
                name: agent.card.name,
            }),
            None => Seat::Bare(key),
        }));
    };
    let account = host.query(identity_contract::ask::Get { number });
    let (account, (agents, computers)) = futures::try_join!(account, managed(&host, number))?;
    let Some(account) = account else {
        return Ok(None);
    };
    let held = account.keys();
    let keys: Vec<&[u8]> = held.iter().map(|held| held.key.as_slice()).collect();
    let agreements_matter =
        identity_contract::agreements_needed_to_remove_a_senior_key(held.len()) > 1;
    let agreements = async {
        match agreements_matter {
            true => {
                let agreed = identity_contract::ask::RemovalAgreements { account: number };
                host.query(agreed).await
            }
            false => Ok(Vec::new()),
        }
    };
    let (validators, agreements) = futures::try_join!(validating(&host, &keys), agreements)?;
    let keys = held
        .iter()
        .map(|held| key_of(&validators, held.key.clone(), Some(held)))
        .collect();
    Ok(Some(Seat::Account(Account {
        number,
        kind: account.kind(),
        name: account.card.name,
        avatar: account.card.avatar,
        keys,
        agents,
        computers,
        agreements,
    })))
}

// The account holding `key` that does not act, by its name and why not
// (`design::note`); `None` for a key no account holds.
async fn held_by(
    host: &Host,
    key: &[u8],
) -> Result<Option<(identity_contract::Account, &'static str)>, Error> {
    let references = vec![Reference::Key(key.to_vec())];
    let resolved = host
        .query(identity_contract::ask::Resolve { references })
        .await?;
    let Some(number) = resolved.into_iter().next().flatten() else {
        return Ok(None);
    };
    let held = host.query(identity_contract::ask::Get { number }).await?;
    Ok(held.and_then(|account| {
        let note = design::note(&account.kind())?;
        Some((account, note))
    }))
}

/// Every agent `manager` manages, and the accounts of the computers they manage.
async fn managed(host: &Host, manager: u64) -> Result<(Vec<Agent>, Vec<u64>), Error> {
    let managed = host
        .query_all(|page| identity_contract::ask::Managed { by: manager, page })
        .await?;
    let standing = managed.into_iter().filter(|account| !account.revoked());
    let is_a_computer =
        |account: &identity_contract::Account| Sort::of(&account.kind()) == Sort::Computer;
    let (computers, listed): (Vec<_>, Vec<_>) = standing.partition(is_a_computer);
    let computers = computers.iter().map(|computer| computer.number).collect();
    let mut answers = whom_they_answer(host, listed.iter().map(|agent| agent.number)).await?;
    let runs_agents = host.seated(agents_trait::NAME).await?;
    let mut names = view::renamed::Names::default();
    let mut agents = Vec::new();
    for agent in listed {
        let kind @ Kind::Program { .. } = agent.kind() else {
            return Err(malformed(say!(
                identity_lists_account_number_as,
                number = agent.number
            )));
        };
        let script = match &kind {
            Kind::Program { script, .. } => script.as_ref(),
            _ => None,
        };
        let is_run_here = match script.zip(runs_agents.as_deref()) {
            Some((script, runs_agents)) => names.same(host, &script.calls, runs_agents).await?,
            None => false,
        };
        let number = agent.number;
        let ownership = answers.remove(&number).unwrap_or(Ownership::Anyone);
        agents.push(Agent {
            number,
            keys: agent.keys().len(),
            name: agent.card.name,
            avatar: agent.card.avatar,
            kind,
            ownership,
            is_run_here,
        });
    }
    Ok((agents, computers))
}

async fn whom_they_answer(
    host: &Host,
    agents: impl Iterator<Item = u64>,
) -> Result<BTreeMap<u64, Ownership>, Error> {
    let accounts: Vec<u64> = agents.collect();
    if accounts.is_empty() {
        return Ok(BTreeMap::new());
    }
    let faces = host
        .query(identity_contract::ask::Faces { accounts })
        .await?;
    let read = faces.iter().flatten().filter_map(|face| face.read());
    Ok(read
        .filter_map(|face| Some((face.number, face.answers?)))
        .collect())
}

pub(crate) enum Found {
    Party(Party),
    Nobody,
    Several,
}

pub(crate) async fn find(host: Host, typed: String) -> Result<Found, Error> {
    use ownership_contract::Party as Owner;
    use policy_view::item::Found as Named;
    Ok(match policy_view::item::find(host, typed).await? {
        Named::Party(Owner::Account(number), _) => Found::Party(Party::Account(number)),
        Named::Party(Owner::Program(program), _) => Found::Party(Party::Program(program)),
        Named::Party(Owner::Group(_) | Owner::Vote, _) | Named::Nobody => Found::Nobody,
        Named::Several => Found::Several,
    })
}

async fn validating(host: &Host, keys: &[&[u8]]) -> Result<BTreeSet<Vec<u8>>, Error> {
    let asked = keys.iter().map(|key| {
        let key = key.to_vec();
        host.query(valset_contract::ask::Membership { key })
    });
    let members = try_join_all(asked).await?.into_iter().flatten();
    let validating = members.filter(|member| member.role == valset_contract::Role::Validator);
    Ok(validating.map(|member| member.key).collect())
}

fn key_of(
    validators: &BTreeSet<Vec<u8>>,
    key: Vec<u8>,
    held: Option<&identity_contract::Key>,
) -> Key {
    Key {
        label: held.and_then(|held| held.label.clone()),
        scheme: held.map(|held| held.scheme),
        added_at: held.map(|held| held.added_at),
        validator: validators.contains(&key),
        key,
    }
}
