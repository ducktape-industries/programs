//! Work an agent hands to an account and gets back done, where every other account answers an agent's
//! own turns. Its provider is Google Antigravity, whose terms ask that its own program (`agy`) signs in,
//! keeps the sign-in and does the work, all on the node that holds the account, and that the account
//! works for its owner alone: so it answers no turn, and is in no list of ways or models that do.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::adapt::Provider;

#[cfg(test)]
mod tests;

pub const PROVIDER: &str = "antigravity";
pub const PROVIDER_NAME: &str = "Google Antigravity";
pub const BASE: &str = "https://antigravity.google";
pub const WAY: &str = "google-ai-plan";
pub const TARGET: &str = "/work";
pub const NO_TURNS: &str =
    "a Google Antigravity account answers no agent's turn: hand it work with model's Hand";

const MODEL: &str = "gemini-";
const REMOTES: [&str; 2] = ["duck://", "https://"];
const NODES: [&str; 2] = ["https://", "http://"];

/// Work for a handed account's program, done in a folder of its own that is gone once it ends.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub prompt: String,
    pub model: String,
    pub code: Option<Code>,
}

/// The commit the work starts from: a git remote (duck:// or https://), and for a duck:// one a node of
/// its network to fetch it from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Code {
    pub remote: String,
    pub node: Option<String>,
    pub commit: String,
}

/// What came of the work: its answer, the files it changed as a patch over the commit it started from
/// (empty for none), and each step it was not let take.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Done {
    pub answer: String,
    pub patch: String,
    pub not_done: Vec<String>,
}

fn starts(text: &str, with: &[&str]) -> bool {
    let is_one_word = !text.contains(|c: char| c.is_whitespace() || c.is_control());
    is_one_word && with.iter().any(|start| text.starts_with(start))
}

impl Work {
    pub fn checked(&self) -> Result<(), String> {
        if self.prompt.trim().is_empty() {
            return Err("work is handed over with a prompt that says it".to_owned());
        }
        if !starts(&self.model, &[MODEL]) {
            return Err(format!(
                "{PROVIDER_NAME} is handed work for a {MODEL} model, not {:?}: others need data sharing turned on",
                self.model
            ));
        }
        self.code.as_ref().map_or(Ok(()), Code::checked)
    }
}

impl Code {
    fn checked(&self) -> Result<(), String> {
        if !starts(&self.remote, &REMOTES) {
            return Err(format!(
                "code comes from a git remote at duck:// or https://, not {:?}",
                self.remote
            ));
        }
        let node = self.node.as_deref();
        if let Some(node) = node.filter(|node| !starts(node, &NODES)) {
            return Err(format!("a node is reached at http(s)://, not {node:?}"));
        }
        let is_full = [40, 64].contains(&self.commit.len());
        let is_hex = self.commit.bytes().all(|byte| byte.is_ascii_hexdigit());
        match is_full && is_hex {
            true => Ok(()),
            false => Err(format!(
                "code is named by its full commit id, not {:?}",
                self.commit
            )),
        }
    }
}

/// The provider an account's base is: one that answers turns, or the one that is handed work.
pub fn provider_of(base: &str) -> Option<&'static str> {
    match base == BASE {
        true => Some(PROVIDER),
        false => Provider::serving(base).map(Provider::word),
    }
}

/// Every provider an account may be of.
pub fn providers() -> impl Iterator<Item = &'static str> {
    let answering = Provider::ALL.into_iter().map(Provider::word);
    answering.chain([PROVIDER])
}
