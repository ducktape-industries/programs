//! Typed reads: who the seated key is and whom each of its agents answers (identity), the
//! account a typed name or number is, and whether each of its keys validates (valset). Rows keep
//! what the programs said; they are worded only when drawn.
use identity_contract::view::Removal;
use identity_contract::{Being, Kind, Ownership, PageRequest, Party, Reference, Script, Standing};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use view::host::malformed;
use view::prelude::*;

pub(crate) const HARNESS: &str = "ducktape-industries/harness";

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
    #[serde(default, with = "view::borsh_bytes")]
    pub being: Option<Being>,
    #[serde(default, with = "view::borsh_bytes")]
    pub avatar: Option<abi::BlobId>,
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
    // the card's picture and bio: Change photo keeps the bio as it is
    #[serde(with = "view::borsh_bytes")]
    pub avatar: Option<abi::BlobId>,
    pub bio: Option<String>,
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
    pub names: BTreeMap<u64, String>,
    #[serde(default)]
    pub on_harness: bool,
    // its card's picture and bio, which its manager sets as their own
    #[serde(with = "view::borsh_bytes")]
    pub avatar: Option<abi::BlobId>,
    pub bio: Option<String>,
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
                "Resume",
                identity_contract::Op::Resume { account },
            ),
            Standing::Active | Standing::Revoked => (
                "suspend",
                "Suspend",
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

    pub fn harnessed(&self) -> Option<&Script> {
        self.script().filter(|_| self.on_harness)
    }

    pub fn party_name(&self, party: &Party) -> String {
        match party {
            Party::Account(person) => match self.names.get(person) {
                Some(name) => name.clone(),
                None => format!("#{person}"),
            },
            Party::Program(program) => program.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub label: Option<String>,
    pub key: Vec<u8>,
    pub validator: bool,
    #[serde(default, with = "view::borsh_bytes")]
    pub removal: Removal,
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
        .ok_or_else(|| malformed("the session's signer is not hexadecimal".into()))?;
    let Some(number) = number else {
        // the host resolves no account for a suspended agent's key, which
        // identity still holds (and so refuses to create an account with)
        let held = held_by(&host, &key).await?;
        let key = key_of(&validators(&host).await?, key, None, Removal::Kept);
        return Ok(Some(match held {
            Some((agent, note)) => Seat::Stopped(Stopped {
                key,
                note: format!(
                    "This key belongs to {}, {note} by its manager.",
                    agent.card.name
                ),
                number: agent.number,
                being: agent.being(),
                avatar: agent.card.avatar,
                name: agent.card.name,
            }),
            None => Seat::Bare(key),
        }));
    };
    let Some(account) = host.query(identity_contract::ask::Get { number }).await? else {
        return Ok(None);
    };
    let validators = validators(&host).await?;
    let held = account.keys();
    let agreements_matter =
        identity_contract::agreements_needed_to_remove_a_senior_key(held.len()) > 1;
    let agreements = match agreements_matter {
        true => {
            host.query(identity_contract::ask::RemovalAgreements { account: number })
                .await?
        }
        false => Vec::new(),
    };
    let keys = held
        .iter()
        .map(|held_key| {
            let removal = identity_contract::view::removal(held, &agreements, &key, held_key);
            key_of(&validators, held_key.key.clone(), Some(held_key), removal)
        })
        .collect();
    let agents = agents(&host, number).await?;
    Ok(Some(Seat::Account(Account {
        number,
        kind: account.kind(),
        name: account.card.name,
        avatar: account.card.avatar,
        bio: account.card.bio,
        keys,
        agents,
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

/// Every agent `manager` manages.
async fn agents(host: &Host, manager: u64) -> Result<Vec<Agent>, Error> {
    let listed = host
        .query_all(|after| identity_contract::ask::Managed {
            by: manager,
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    let narrowed: BTreeMap<u64, Ownership> = match listed.is_empty() {
        true => BTreeMap::new(),
        false => host
            .query_all(|after| identity_contract::ask::Narrowed {
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await?
            .into_iter()
            .collect(),
    };
    let mut names = view::renamed::Names::default();
    let mut agents = Vec::new();
    for agent in listed
        .into_iter()
        .filter(identity_contract::view::account_listed)
    {
        let kind @ Kind::Program { .. } = agent.kind() else {
            return Err(malformed(format!(
                "identity lists account {} as managed, and it is not",
                agent.number
            )));
        };
        let on_harness = match &kind {
            Kind::Program {
                script: Some(script),
                ..
            } => names.same(host, &script.calls, HARNESS).await?,
            _ => false,
        };
        let number = agent.number;
        let ownership = narrowed.get(&number).cloned().unwrap_or(Ownership::Anyone);
        agents.push(Agent {
            number,
            keys: agent.keys().len(),
            name: agent.card.name,
            avatar: agent.card.avatar,
            bio: agent.card.bio,
            kind,
            ownership,
            names: BTreeMap::new(),
            on_harness,
        });
    }
    let named: BTreeSet<u64> = agents
        .iter()
        .flat_map(|agent| agent.ownership.accounts())
        .collect();
    if named.is_empty() {
        return Ok(agents);
    }
    let names: BTreeMap<u64, String> = host
        .query_all(|after| identity_contract::ask::List {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?
        .into_iter()
        .filter(|account| named.contains(&account.number))
        .map(|account| {
            let name = view::design::named(&account.card.name, &account.kind());
            (account.number, name)
        })
        .collect();
    for agent in &mut agents {
        agent.names = agent
            .ownership
            .accounts()
            .filter_map(|number| Some((number, names.get(&number)?.clone())))
            .collect();
    }
    Ok(agents)
}

pub(crate) enum Found {
    Party(Party),
    Nobody,
    Several,
}

pub(crate) async fn find(host: Host, typed: String) -> Result<Found, Error> {
    let numbered = typed.strip_prefix('#').unwrap_or(&typed).parse::<u64>();
    if let Ok(number) = numbered {
        let references = vec![Reference::Account(number)];
        let resolved = host
            .query(identity_contract::ask::Resolve { references })
            .await?;
        return Ok(match resolved.into_iter().next().flatten() {
            Some(number) => Found::Party(Party::Account(number)),
            None => Found::Nobody,
        });
    }
    let wanted = typed.to_lowercase();
    let matched: Vec<Party> = host
        .query_all(|after| identity_contract::ask::List {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?
        .into_iter()
        .filter(|account| account.card.name.to_lowercase() == wanted)
        .filter(identity_contract::view::account_listed)
        .filter_map(|account| match account.kind() {
            Kind::System(program) => Some(Party::Program(program)),
            Kind::User | Kind::Program { .. } => Some(Party::Account(account.number)),
            Kind::Foreign { .. } => None,
        })
        .collect();
    Ok(match matched.as_slice() {
        [party] => Found::Party(party.clone()),
        [] => Found::Nobody,
        _ => Found::Several,
    })
}

async fn validators(host: &Host) -> Result<BTreeSet<Vec<u8>>, Error> {
    let members = host
        .query_all(|after| valset_contract::ask::Memberships {
            page: valset_contract::PageRequest {
                after,
                ..valset_contract::PageRequest::every()
            },
        })
        .await?;
    Ok(members
        .into_iter()
        .filter(|member| member.role == valset_contract::Role::Validator)
        .map(|member| member.key)
        .collect())
}

fn key_of(
    validators: &BTreeSet<Vec<u8>>,
    key: Vec<u8>,
    held: Option<&identity_contract::Key>,
    removal: Removal,
) -> Key {
    Key {
        label: held.and_then(|held| held.label.clone()),
        scheme: held.map(|held| held.scheme),
        added_at: held.map(|held| held.added_at),
        validator: validators.contains(&key),
        key,
        removal,
    }
}
