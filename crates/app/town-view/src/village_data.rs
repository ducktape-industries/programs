//! Render-independent town roster and compute objects, read only from public queries.
//!
//! `read` is finite and does not poll, create conversations, send prompts or infer presence.
//! The caller owns refresh/coalescing on the rows harness, identity and compute
//! answer it from, and must discard a pending read when the host session/chain changes.
//! Keep the previous snapshot visibly stale on error; an error is not an empty village.
//!
//! Harness supplies exact open conversations and bindings, not a grouping policy.
//! Keep those facts; do not infer singleton/per-place policy from names or counts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use futures::{StreamExt, TryStreamExt};
use view::prelude::{Error, Host};

const AGENT_READS: usize = 4;

/// A collected view, not an atomic cross-program transaction. Every individual listing
/// follows all its pages (the SDK restarts stale cursors). Warnings identify inconsistent
/// rows observed across listings; missing/failed queries instead fail the complete read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub agents: Vec<Agent>,
    /// Identity directory only. These people are not implied online or in the town.
    pub people: Vec<Person>,
    pub objects: Vec<Object>,
    pub warnings: Vec<Warning>,
}

/// Replace only this domain after a successful agent read in the same viewer/chain epoch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentSnapshot {
    pub agents: Vec<Agent>,
    pub people: Vec<Person>,
    pub warnings: Vec<Warning>,
}

/// Replace only this domain after a successful resource read in the same viewer/chain epoch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectSnapshot {
    pub objects: Vec<Object>,
    pub warnings: Vec<Warning>,
}

impl Snapshot {
    /// Combine independently read domains. Neither must come from a different identity epoch.
    pub fn from_domains(agents: AgentSnapshot, objects: ObjectSnapshot) -> Self {
        let mut warnings = agents.warnings;
        warnings.extend(objects.warnings);
        warnings.sort();
        warnings.dedup();
        Self {
            agents: agents.agents,
            people: agents.people,
            objects: objects.objects,
            warnings,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub account: u64,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Active,
    Suspended,
    Revoked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub account: u64,
    pub name: String,
    pub manager: u64,
    pub standing: Standing,
    /// Actual configuration/routing failures, never translated into "idle".
    pub configuration_problem: Option<String>,
    /// Canonical/current conversation only if it survived identity and open-row checks.
    pub current: Option<u64>,
    /// Exact open conversations sorted by stable numeric ID, not recent activity.
    pub conversations: Vec<Conversation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub id: u64,
    pub place: String,
    pub title: String,
    pub topic: Option<String>,
    /// A matching open row in Bound with the same account, id and exact place.
    pub bound: bool,
    pub activity: Activity,
    pub last_height: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Learning,
    Compacting,
    Asked,
    Running,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub node: Vec<u8>,
    pub reserved: bool,
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Warning {
    MissingAgentIdentity(u64),
    NonAgentIdentity(u64),
    DuplicateAgent(u64),
    ForeignConversation {
        agent: u64,
        conversation: u64,
        owner: u64,
    },
    DuplicateConversation {
        agent: u64,
        conversation: u64,
    },
    OpenCountChanged {
        agent: u64,
        reported: u64,
        observed: u64,
    },
    CurrentNotOpen {
        agent: u64,
        conversation: u64,
    },
    StaleBinding {
        agent: u64,
        conversation: u64,
    },
    DuplicateOffer(Vec<u8>),
}

/// Roster rows collected from the public harness queries.
pub struct AgentRows {
    pub card: harness_contract::AgentCard,
    pub sessions: Vec<harness_contract::Session>,
    pub bound: Vec<harness_contract::ThreadRow>,
}

#[derive(Default)]
pub struct Rows {
    pub accounts: Vec<identity_contract::Account>,
    pub agents: Vec<AgentRows>,
    pub offers: Vec<(Vec<u8>, compute_contract::Terms)>,
}

impl Snapshot {
    pub fn from_rows(rows: Rows) -> Self {
        let mut snapshot = Self::default();
        let accounts: BTreeMap<_, _> = rows.accounts.into_iter().map(|a| (a.number, a)).collect();
        snapshot.people = accounts
            .values()
            .filter(|account| matches!(account.control, identity_contract::Control::User { .. }))
            .map(|account| Person {
                account: account.number,
                name: account.card.name.clone(),
            })
            .collect();
        let mut seen = BTreeSet::new();
        for rows in rows.agents {
            let number = rows.card.setup.agent;
            if !seen.insert(number) {
                snapshot.warnings.push(Warning::DuplicateAgent(number));
                continue;
            }
            let Some(account) = accounts.get(&number) else {
                snapshot
                    .warnings
                    .push(Warning::MissingAgentIdentity(number));
                continue;
            };
            let identity_contract::Control::Program { life, .. } = &account.control else {
                snapshot.warnings.push(Warning::NonAgentIdentity(number));
                continue;
            };
            let standing = match life {
                identity_contract::Life::Active { .. } => Standing::Active,
                identity_contract::Life::Suspended { .. } => Standing::Suspended,
                identity_contract::Life::Revoked => Standing::Revoked,
            };
            let agent = agent_of(
                rows,
                account.card.name.clone(),
                standing,
                &mut snapshot.warnings,
            );
            snapshot.agents.push(agent);
        }
        snapshot.agents.sort_by_key(|agent| agent.account);
        let mut offers = BTreeMap::new();
        for (node, terms) in rows.offers {
            let object = Object {
                node: node.clone(),
                reserved: terms.reserved,
                labels: terms.labels,
            };
            if offers.insert(node.clone(), object).is_some() {
                snapshot.warnings.push(Warning::DuplicateOffer(node));
            }
        }
        snapshot.objects = offers.into_values().collect();
        snapshot.warnings.sort();
        snapshot.warnings.dedup();
        snapshot
    }
}

fn agent_of(
    rows: AgentRows,
    name: String,
    standing: Standing,
    warnings: &mut Vec<Warning>,
) -> Agent {
    let AgentRows {
        card,
        sessions,
        bound,
    } = rows;
    let setup = card.setup;
    let account = setup.agent;
    let mut conversations: BTreeMap<u64, harness_contract::Session> = BTreeMap::new();
    for session in sessions {
        let row = &session.row;
        if row.agent != account {
            warnings.push(Warning::ForeignConversation {
                agent: account,
                conversation: row.id,
                owner: row.agent,
            });
            continue;
        }
        if let Some(old) = conversations.get(&row.id) {
            warnings.push(Warning::DuplicateConversation {
                agent: account,
                conversation: row.id,
            });
            // A newer observation wins; at equal height a closed row is a tombstone.
            if (old.row.last_height, old.row.closed) >= (row.last_height, row.closed) {
                continue;
            }
        }
        conversations.insert(row.id, session);
    }
    conversations.retain(|_, session| !session.row.closed);
    let mut bindings = BTreeSet::new();
    for row in bound {
        let matched = conversations.get(&row.id).is_some_and(|session| {
            !row.closed && row.agent == account && row.place == session.row.place
        });
        if matched {
            bindings.insert(row.id);
        } else {
            warnings.push(Warning::StaleBinding {
                agent: account,
                conversation: row.id,
            });
        }
    }
    let observed = conversations.len() as u64;
    if card.open != observed {
        warnings.push(Warning::OpenCountChanged {
            agent: account,
            reported: card.open,
            observed,
        });
    }
    let current = setup.current.filter(|id| {
        if conversations.contains_key(id) {
            true
        } else {
            warnings.push(Warning::CurrentNotOpen {
                agent: account,
                conversation: *id,
            });
            false
        }
    });
    let conversations = conversations
        .into_values()
        .map(|session| {
            let row = session.row;
            Conversation {
                id: row.id,
                place: row.place,
                title: row.title,
                topic: session.topic,
                bound: bindings.contains(&row.id),
                last_height: row.last_height,
                activity: match row.asking {
                    harness_contract::Asking::Idle => Activity::Idle,
                    harness_contract::Asking::Learning => Activity::Learning,
                    harness_contract::Asking::Compacting { .. } => Activity::Compacting,
                    harness_contract::Asking::Asked { .. } => Activity::Asked,
                    harness_contract::Asking::Running => Activity::Running,
                },
            }
        })
        .collect();
    Agent {
        account,
        name,
        manager: setup.manager,
        standing,
        configuration_problem: setup.configured.problem(&setup.path),
        current,
        conversations,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadSource {
    Accounts,
    Agents,
    Conversations(u64),
    Bindings(u64),
    ComputeOffers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    pub source: ReadSource,
    pub code: String,
    pub message: String,
}

impl ReadError {
    fn at(source: ReadSource, error: Error) -> Self {
        Self {
            source,
            code: error.code,
            message: error.message,
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {} ({})", self.source, self.message, self.code)
    }
}

impl std::error::Error for ReadError {}

fn page(after: Option<Vec<u8>>) -> identity_contract::PageRequest {
    identity_contract::PageRequest {
        after,
        ..identity_contract::PageRequest::every()
    }
}

async fn accounts(host: &Host) -> Result<Vec<identity_contract::Account>, ReadError> {
    host.query_all(|after| identity_contract::ask::List { page: page(after) })
        .await
        .map_err(|e| ReadError::at(ReadSource::Accounts, e))
}

async fn cards(host: &Host) -> Result<Vec<harness_contract::AgentCard>, ReadError> {
    host.query_all(|after| harness_contract::ask::Cards { page: page(after) })
        .await
        .map_err(|e| ReadError::at(ReadSource::Agents, e))
}

async fn offers(host: &Host) -> Result<Vec<(Vec<u8>, compute_contract::Terms)>, ReadError> {
    let offered = host
        .query_all(|after| compute_contract::ask::Offers { page: page(after) })
        .await
        .map_err(|e| ReadError::at(ReadSource::ComputeOffers, e))?;
    let mut ruled = Vec::with_capacity(offered.len());
    for (node, _) in offered {
        let terms = host
            .query(compute_contract::ask::Terms { node: node.clone() })
            .await
            .map_err(|e| ReadError::at(ReadSource::ComputeOffers, e))?;
        ruled.push((node, terms));
    }
    Ok(ruled)
}

async fn agents(
    host: &Host,
    cards: Vec<harness_contract::AgentCard>,
) -> Result<Vec<AgentRows>, ReadError> {
    futures::stream::iter(cards.into_iter().map(|card| async move {
        let agent = card.setup.agent;
        let sessions = async {
            host.query_all(|after| harness_contract::ask::Sessions {
                agent,
                status: Some(harness_contract::SessionStatus::Live),
                page: page(after),
            })
            .await
            .map_err(|e| ReadError::at(ReadSource::Conversations(agent), e))
        };
        let bound = async {
            host.query_all(|after| harness_contract::ask::Bound {
                agent,
                page: page(after),
            })
            .await
            .map_err(|e| ReadError::at(ReadSource::Bindings(agent), e))
        };
        let (sessions, bound) = futures::try_join!(sessions, bound)?;
        Ok::<_, ReadError>(AgentRows {
            card,
            sessions,
            bound,
        })
    }))
    .buffer_unordered(AGENT_READS)
    .try_collect()
    .await
}

/// One all-or-error collection. Cards avoid prompts; Sessions::Live avoids closed history.
/// Four agent reads at most run concurrently. This function owns no subscriptions or cache.
/// Use the domain readers for compute-only/harness-only changes, not this full read.
#[cfg(test)]
pub async fn read(host: &Host) -> Result<Snapshot, ReadError> {
    let (accounts, cards, offers) = futures::try_join!(accounts(host), cards(host), offers(host))?;
    let agents = agents(host, cards).await?;
    Ok(Snapshot::from_rows(Rows {
        accounts,
        agents,
        offers,
    }))
}

/// Read the agent/people domain only. No compute calls; all pages or an error.
/// Preserve the previous agent domain on same-epoch failure, not an empty replacement.
pub async fn read_agents(host: &Host) -> Result<AgentSnapshot, ReadError> {
    let (accounts, cards) = futures::try_join!(accounts(host), cards(host))?;
    let agents = agents(host, cards).await?;
    let snapshot = Snapshot::from_rows(Rows {
        accounts,
        agents,
        offers: vec![],
    });
    Ok(AgentSnapshot {
        agents: snapshot.agents,
        people: snapshot.people,
        warnings: snapshot.warnings,
    })
}

/// Read compute objects only. No harness or identity calls, even if a compute write triggered it.
/// Preserve the previous object domain on same-epoch failure, not an empty replacement.
pub async fn read_objects(host: &Host) -> Result<ObjectSnapshot, ReadError> {
    let snapshot = Snapshot::from_rows(Rows {
        offers: offers(host).await?,
        ..Rows::default()
    });
    Ok(ObjectSnapshot {
        objects: snapshot.objects,
        warnings: snapshot.warnings,
    })
}

#[cfg(test)]
mod tests;
