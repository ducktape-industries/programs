//! The rows a reader of harness follows: what a block has to write for each thing it shows to move.
use crate::external::{EXTERNAL, EXTERNAL_AGENTS};
use crate::state::*;
use crate::usage::{RECORDS, stats};
use identity_contract::AccountNumber;

/// What a reader shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    /// Every agent, and where each of its conversations stands.
    Agents,
    /// One agent's conversations, who may start them, its places and spending.
    Agent(AccountNumber),
    /// One conversation, down to its frames.
    Conversation(u64),
    /// What every agent spent, and which conversations stopped.
    Spending,
    /// The models a provider offers.
    Models,
    /// Each agent's conversations by the places they are bound to, and their topics.
    Places,
}

impl Rows {
    fn prefixes(&self) -> Vec<Vec<u8>> {
        let models = [
            PROVIDER_WINDOWS.key(&()),
            PROVIDER_MODELS.key(&()),
            GATEWAYS.key(&()),
        ];
        let mut rows = match self {
            Rows::Agents => vec![
                THREADS.key(&()),
                EXTERNAL.key(&()),
                LAST_TURNS.key(&()),
                SEALED_ANSWERS.key(&()),
                TOPICS.key(&()),
                TALLIES.key(&()),
                MODEL_KEPT.key(&()),
                ARMED.key(&()),
                FINAL_ERRORS.key(&()),
                CURRENT.key(&()),
                EXTERNAL_AGENTS.key(&()),
                BY_AGENT.key(&()),
                OPEN_BY_AGENT.key(&()),
            ],
            Rows::Agent(agent) => vec![
                BY_AGENT.key(agent),
                OPEN_BY_AGENT.key(agent),
                BOUND.key(agent),
                CONVERSATIONS.key(agent),
                OWNERS.key(),
                RECORDS.key(agent),
                stats::hours_of(*agent),
            ],
            Rows::Conversation(thread) => {
                let of_it = [
                    THREADS.key(thread),
                    EXTERNAL.key(thread),
                    LAST_TURNS.key(thread),
                    SEALED_ANSWERS.key(thread),
                    TOPICS.key(thread),
                    TALLIES.key(thread),
                    MODEL_KEPT.key(thread),
                    ARMED.key(thread),
                    CALLS.key(thread),
                    WITHHELD.key(thread),
                    PARTIALS.key(thread),
                    FINAL_ERRORS.key(&()),
                ];
                let payloads = [FRAMES.under(thread), HELD.under(thread)];
                of_it
                    .into_iter()
                    .chain(payloads.into_iter().flatten())
                    .collect()
            }
            Rows::Spending => vec![stats::STATS.key(&()), FINAL_ERRORS.key(&())],
            Rows::Models => Vec::new(),
            Rows::Places => vec![
                CURRENT.key(&()),
                EXTERNAL_AGENTS.key(&()),
                BY_AGENT.key(&()),
                OPEN_BY_AGENT.key(&()),
                BOUND.key(&()),
                PLACES.key(&()),
                TOPICS.key(&()),
            ],
        };
        let of_models = !matches!(self, Rows::Spending | Rows::Places);
        if of_models {
            rows.extend(models);
        }
        rows
    }
}

impl ::program::Reads for Rows {
    fn touched_by(&self, _: &str, keys: &[Vec<u8>]) -> bool {
        let rows = self.prefixes();
        keys.iter()
            .any(|key| rows.iter().any(|row| key.starts_with(row)))
    }

    fn read_under(&self, _: &str) -> Option<Vec<Vec<u8>>> {
        Some(self.prefixes())
    }
}

#[cfg(test)]
mod tests;
