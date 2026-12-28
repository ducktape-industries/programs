//! Which provider login an account is, told to whoever added it alone: AskLogin names an X25519 key,
//! and the node holding the login seals the provider's own answer to it, in the row Login reads.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde_json::Value;

use crate::usage::Source;

#[cfg(test)]
mod tests;

const CLAUDE_PROFILE: &str = "https://api.anthropic.com/api/oauth/profile";

/// What a login was last asked: the key it is answered to, and the answer once its node gave one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Login {
    pub to: [u8; 32],
    pub named: Option<Named>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Named {
    /// The email the provider names the login by, as an age file to the key asked with.
    Sealed(Vec<u8>),
    Unnamed(String),
}

pub fn address(source: Source) -> &'static str {
    match source {
        Source::ClaudeLogin => CLAUDE_PROFILE,
        Source::ChatGptLogin => source.address(),
    }
}

pub fn named(source: Source, status: u16, answered: &[u8]) -> Result<String, String> {
    let address = address(source);
    if !(200..300).contains(&status) {
        return Err(format!("{address} answered {status}"));
    }
    let value: Value = serde_json::from_slice(answered)
        .map_err(|error| format!("{address} answered no JSON: {error}"))?;
    let email = match source {
        Source::ClaudeLogin => value.get("account").and_then(|held| held.get("email")),
        Source::ChatGptLogin => value.get("email"),
    };
    match email.and_then(Value::as_str) {
        Some(email) if !email.is_empty() => Ok(email.to_owned()),
        _ => Err(format!("{address} named no email for this login")),
    }
}
